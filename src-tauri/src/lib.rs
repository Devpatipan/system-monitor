use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{Emitter, Manager, State};

const TOP: usize = 15;

/// โปรแกรมที่ Windows ต้องมีตลอดเวลา ปิดแล้วจอฟ้าหรือเครื่องรีสตาร์ททันที — ปฏิเสธเสมอ แม้รันแบบ admin
const CRITICAL: &[&str] = &[
    "[system process]", // pid 0 (idle)
    "system",
    "registry",
    "secure system",
    "memory compression",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
];

fn is_critical(name: &str) -> bool {
    CRITICAL.contains(&name.to_lowercase().as_str())
}

/// process หนึ่งตัวตามที่อ่านได้จากเครื่อง
#[derive(Clone)]
struct Proc {
    pid: u32,
    name: String,
    cpu: f32, // % ของทั้งเครื่อง (หารจำนวน core แล้ว เหมือน Task Manager)
    mem: u64, // bytes (working set)
}

/// หนึ่งแถวในตาราง: process เดียว หรือทุกตัวที่ชื่อเดียวกันรวมกัน (count > 1)
#[derive(Serialize, Clone, Debug, PartialEq)]
struct Row {
    pid: u32, // ของตัวแรกในกลุ่ม
    name: String,
    count: u32,
    cpu: f32,
    mem: u64,
    critical: bool,
}

/// สิ่งที่ผู้ใช้เลือกดูในตาราง
#[derive(Deserialize, Clone, Default)]
struct View {
    filter: String, // ค้นจากชื่อ (ไม่สนตัวพิมพ์) หรือ PID ตรงตัว
    group: bool,    // รวมโปรแกรมชื่อเดียวกันเป็นแถวเดียว
}

#[derive(Serialize, Clone)]
struct Tops {
    proc_count: usize,  // process ทั้งเครื่อง
    match_count: usize, // แถวที่ตรงกับ filter (หลังรวมชื่อ)
    top_cpu: Vec<Row>,
    top_mem: Vec<Row>,
}

/// กรอง → รวมชื่อ → เรียง → ตัด 15 อันดับ (ฟังก์ชันล้วน ทดสอบได้โดยไม่แตะเครื่อง)
fn tops(procs: &[Proc], view: &View) -> Tops {
    let needle = view.filter.trim().to_lowercase();
    let matched = procs
        .iter()
        .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle) || p.pid.to_string() == needle);

    let mut rows: Vec<Row> = if view.group {
        let mut by_name: HashMap<String, Row> = HashMap::new();
        for p in matched {
            by_name
                .entry(p.name.to_lowercase())
                .and_modify(|r| {
                    r.count += 1;
                    r.cpu += p.cpu;
                    r.mem += p.mem;
                })
                .or_insert_with(|| row(p));
        }
        by_name.into_values().collect()
    } else {
        matched.map(row).collect()
    };

    let match_count = rows.len();
    // ค่าเท่ากันต้องมีลำดับตายตัว (แรม แล้ว pid) ไม่งั้นแถวที่ CPU 0.0 จะสลับที่กันมั่วทุกวินาที
    rows.sort_by(|a, b| b.mem.cmp(&a.mem).then(a.pid.cmp(&b.pid)));
    let top_mem = rows.iter().take(TOP).cloned().collect();
    rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem.cmp(&a.mem)).then(a.pid.cmp(&b.pid)));
    rows.truncate(TOP);
    Tops { proc_count: procs.len(), match_count, top_cpu: rows, top_mem }
}

fn row(p: &Proc) -> Row {
    Row { pid: p.pid, name: p.name.clone(), count: 1, cpu: p.cpu, mem: p.mem, critical: is_critical(&p.name) }
}

#[derive(Serialize, Clone)]
struct Stats {
    cpu: f32,
    mem_used: u64,
    mem_total: u64,
    disk_used: u64,
    disk_total: u64,
    net_down: u64, // bytes ตั้งแต่รอบก่อน (~1 วิ)
    net_up: u64,
    #[serde(flatten)]
    tops: Tops,
}

/// ใช้ร่วมกันระหว่าง thread ที่อ่านค่าเครื่อง กับคำสั่งจากหน้าจอ
#[derive(Default)]
struct Shared {
    view: View,
    procs: Vec<Proc>, // ผลรอบล่าสุด เก็บไว้ให้ค้นหา/สลับมุมมองได้ทันทีโดยไม่ต้องรอรอบถัดไป
}
type SharedState = Arc<Mutex<Shared>>;

// sysinfo อ่าน CPU รวมผ่าน PDH counter ชื่ออังกฤษ ซึ่งบางเครื่อง Windows ลงทะเบียนเสีย (ได้ 0% ตลอด)
// จึงถาม kernel ตรง ๆ แทน: คืน (idle, total) สะสมตั้งแต่บูต หน่วย 100ns
#[cfg(windows)]
fn cpu_times() -> (u64, u64) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        // FILETIME = u32 สองตัว (little-endian) มี layout เดียวกับ u64
        fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    }
    let (mut idle, mut kernel, mut user) = (0, 0, 0);
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (idle, kernel + user) // kernel รวม idle อยู่แล้ว
}

/// adapter เสมือน (VPN, Hyper-V, WSL, VM): ข้อมูลที่วิ่งผ่านจะถูกนับอีกรอบที่การ์ดจริง จึงไม่นับ
// ponytail: เดาจากชื่อ adapter; ถ้าเลขยังเพี้ยนให้เปลี่ยนไปถาม Windows ว่า adapter ไหนเป็นฮาร์ดแวร์จริง (GetIfTable2)
fn is_virtual_adapter(name: &str) -> bool {
    let n = name.to_lowercase();
    ["loopback", "vethernet", "virtual", "vmware", "vpn", "wsl", "hyper-v", "tailscale", "zerotier", "wireguard", "tap-", "tunnel", "warp"]
        .iter()
        .any(|k| n.contains(k))
}

struct Sampler {
    #[cfg(windows)]
    cpu_prev: (u64, u64),
    sys: System,
    disks: Disks,
    nets: Networks,
    tick: u32,
}

impl Sampler {
    fn new() -> Result<Self, String> {
        Ok(Self {
            #[cfg(windows)]
            cpu_prev: cpu_times(),
            sys: System::new().map_err(|e| e.to_string())?,
            disks: Disks::new_with_refreshed_list().map_err(|e| e.to_string())?,
            nets: Networks::new_with_refreshed_list().map_err(|e| e.to_string())?,
            tick: 0,
        })
    }

    fn sample(&mut self, shared: &Mutex<Shared>) -> Stats {
        #[cfg(not(windows))]
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        // ขอแค่ CPU กับแรม ไม่อ่าน disk I/O, path, cmdline ของทุก process
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        self.nets.refresh(true);
        // disk เปลี่ยนช้า อ่านทุก 30 วิพอ
        if self.tick % 30 == 0 {
            self.disks.refresh(true);
        }
        self.tick += 1;

        #[cfg(windows)]
        let cpu = {
            let (idle, total) = cpu_times();
            let (d_idle, d_total) = (idle - self.cpu_prev.0, total - self.cpu_prev.1);
            self.cpu_prev = (idle, total);
            if d_total == 0 { 0.0 } else { 100.0 * (1.0 - d_idle as f32 / d_total as f32) }
        };
        #[cfg(not(windows))]
        let cpu = self.sys.global_cpu_usage();

        let cores = thread::available_parallelism().map_or(1.0, |n| n.get() as f32);
        let (disk_total, disk_free) = self
            .disks
            .iter()
            .fold((0, 0), |(t, f), d| (t + d.total_space(), f + d.available_space()));
        let (net_down, net_up) = self
            .nets
            .iter()
            .filter(|(name, _)| !is_virtual_adapter(&name.to_string_lossy()))
            .fold((0, 0), |(d, u), (_, n)| (d + n.received(), u + n.transmitted()));

        let procs: Vec<Proc> = self
            .sys
            .processes()
            .values()
            .map(|p| Proc {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: p.cpu_usage() / cores,
                mem: p.memory(),
            })
            .collect();

        let mut shared = shared.lock().unwrap();
        let tops = tops(&procs, &shared.view);
        shared.procs = procs;

        Stats {
            cpu,
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            disk_used: disk_total - disk_free,
            disk_total,
            net_down,
            net_up,
            tops,
        }
    }
}

/// เปลี่ยนคำค้นหรือโหมดรวมชื่อ แล้วคืนตารางใหม่ทันทีจากข้อมูลรอบล่าสุด
#[tauri::command]
fn set_view(view: View, state: State<SharedState>) -> Tops {
    let mut shared = state.lock().unwrap();
    shared.view = view;
    tops(&shared.procs, &shared.view)
}

// error ของคำสั่งปิดโปรแกรมเป็นรหัสสั้น ๆ ให้หน้าจอแปลเป็นภาษาที่ผู้ใช้เลือก:
// self | critical | gone | changed | denied
fn refuse(pid: Option<u32>, name: &str) -> Result<(), String> {
    if pid == Some(std::process::id()) {
        return Err("self".into());
    }
    if is_critical(name) {
        return Err("critical".into());
    }
    Ok(())
}

/// ปิด process ตาม pid — ต้องส่งชื่อที่ผู้ใช้เห็นตอนกดยืนยันมาด้วย
/// เพราะ Windows นำ pid กลับมาใช้ซ้ำ: ถ้าตัวเดิมปิดไปเองแล้วเลขตกเป็นของโปรแกรมอื่น จะไม่ปิดผิดตัว
#[tauri::command]
fn kill_process(pid: u32, name: String) -> Result<(), String> {
    refuse(Some(pid), &name)?;
    let mut sys = System::new().map_err(|e| e.to_string())?;
    let pid = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    let proc = sys.process(pid).ok_or("gone")?;
    let real_name = proc.name().to_string_lossy();
    if real_name != name {
        return Err("changed".into());
    }
    refuse(None, &real_name)?;
    if proc.kill() { Ok(()) } else { Err("denied".into()) }
}

#[derive(Serialize)]
struct Killed {
    killed: u32,
    failed: u32,
}

/// ปิดทุก process ที่ชื่อนี้ (ใช้กับแถวที่รวมชื่อ) — ไม่แตะตัวแอปเอง
#[tauri::command]
fn kill_group(name: String) -> Result<Killed, String> {
    refuse(None, &name)?;
    let mut sys = System::new().map_err(|e| e.to_string())?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let me = std::process::id();
    let mut out = Killed { killed: 0, failed: 0 };
    for p in sys.processes().values() {
        if p.pid().as_u32() != me && p.name().to_string_lossy().eq_ignore_ascii_case(&name) {
            if p.kill() { out.killed += 1 } else { out.failed += 1 }
        }
    }
    match out {
        Killed { killed: 0, failed: 0 } => Err("gone".into()),
        Killed { killed: 0, .. } => Err("denied".into()),
        _ => Ok(out),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = SharedState::default();
    tauri::Builder::default()
        .manage(shared.clone())
        .setup(move |app| {
            let handle = app.handle().clone();
            thread::spawn(move || {
                let mut sampler = match Sampler::new() {
                    Ok(s) => s,
                    // อ่านค่าเครื่องไม่ได้: บอกหน้าจอซ้ำ ๆ (หน้าจออาจยังโหลดไม่เสร็จตอนส่งครั้งแรก)
                    Err(e) => loop {
                        let _ = handle.emit("stats_error", &e);
                        thread::sleep(Duration::from_secs(1));
                    },
                };
                loop {
                    // ย่อหน้าต่างอยู่ = ไม่มีใครดู ไม่ต้องอ่านค่าเครื่อง
                    let minimized = handle
                        .get_webview_window("main")
                        .and_then(|w| w.is_minimized().ok())
                        .unwrap_or(false);
                    if !minimized {
                        let _ = handle.emit("stats", sampler.sample(&shared));
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![set_view, kill_process, kill_group])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    fn ping() -> Child {
        Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap()
    }

    fn p(pid: u32, name: &str, cpu: f32, mem: u64) -> Proc {
        Proc { pid, name: name.into(), cpu, mem }
    }

    #[test]
    fn tops_filters_groups_and_sorts() {
        let procs = [p(1, "chrome.exe", 2.0, 100), p(2, "Chrome.exe", 3.0, 300), p(3, "code.exe", 4.0, 50), p(44, "csrss.exe", 0.0, 5)];

        let all = tops(&procs, &View::default());
        assert_eq!((all.proc_count, all.match_count), (4, 4));
        assert_eq!(all.top_cpu.iter().map(|r| r.pid).collect::<Vec<_>>(), [3, 2, 1, 44]);
        assert_eq!(all.top_mem.iter().map(|r| r.pid).collect::<Vec<_>>(), [2, 1, 3, 44]);
        assert!(all.top_cpu[3].critical && !all.top_cpu[0].critical);

        let grouped = tops(&procs, &View { filter: String::new(), group: true });
        let chrome = &grouped.top_cpu[0];
        assert_eq!((grouped.match_count, chrome.count, chrome.cpu, chrome.mem), (3, 2, 5.0, 400));

        let by_name = tops(&procs, &View { filter: " CHROME ".into(), group: false });
        assert_eq!((by_name.proc_count, by_name.match_count), (4, 2));
        let by_pid = tops(&procs, &View { filter: "44".into(), group: false });
        assert_eq!(by_pid.top_cpu.iter().map(|r| r.pid).collect::<Vec<_>>(), [44]);
    }

    #[test]
    fn virtual_adapters_are_skipped() {
        assert!(is_virtual_adapter("vEthernet (WSL (Hyper-V firewall))"));
        assert!(is_virtual_adapter("Loopback Pseudo-Interface 1"));
        assert!(!is_virtual_adapter("Ethernet"));
        assert!(!is_virtual_adapter("Wi-Fi"));
    }

    #[test]
    fn critical_and_self_are_always_refused() {
        for name in ["csrss.exe", "CSRSS.EXE", "lsass.exe", "System", "svchost.exe"] {
            assert_eq!(kill_process(4, name.into()), Err("critical".into()), "{name}");
            assert_eq!(kill_group(name.into()).err(), Some("critical".into()), "{name}");
        }
        assert_eq!(kill_process(std::process::id(), "x".into()), Err("self".into()));
    }

    #[test]
    fn kill_checks_name_then_kills() {
        let mut child = ping();
        let pid = child.id();
        assert_eq!(kill_process(pid, "notepad.exe".into()), Err("changed".into()));
        assert!(child.try_wait().unwrap().is_none(), "ชื่อไม่ตรงต้องไม่ปิด");
        kill_process(pid, "PING.EXE".into()).unwrap();
        child.wait().unwrap();
        assert_eq!(kill_process(pid, "PING.EXE".into()), Err("gone".into()));
    }

    #[test]
    fn sample_reads_real_machine() {
        let shared = Mutex::new(Shared::default());
        let mut s = Sampler::new().unwrap();
        s.sample(&shared);
        thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let st = s.sample(&shared);
        assert!(st.mem_total > 0 && st.mem_used <= st.mem_total);
        assert!(st.disk_total > 0 && st.disk_used <= st.disk_total);
        assert!(st.cpu > 0.0 && st.cpu <= 100.0, "cpu = {}", st.cpu);
        assert!(st.tops.proc_count > TOP && st.tops.top_cpu.len() == TOP && st.tops.top_mem.len() == TOP);
        assert_eq!(shared.lock().unwrap().procs.len(), st.tops.proc_count);
    }
}
