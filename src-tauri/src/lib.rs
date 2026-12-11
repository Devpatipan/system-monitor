use std::{thread, time::Duration};

use serde::Serialize;
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::Emitter;

#[derive(Serialize, Clone)]
struct Proc {
    pid: u32,
    name: String,
    cpu: f32, // % ของทั้งเครื่อง (หารจำนวน core แล้ว เหมือน Task Manager)
    mem: u64, // bytes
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
    proc_count: usize,
    top_cpu: Vec<Proc>, // เรียงมาแล้ว ส่งแค่ที่จอแสดง
    top_mem: Vec<Proc>,
}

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

const TOP: usize = 15;

struct Sampler {
    #[cfg(windows)]
    cpu_prev: (u64, u64),
    sys: System,
    disks: Disks,
    nets: Networks,
    tick: u32,
}

impl Sampler {
    fn new() -> Self {
        Self {
            #[cfg(windows)]
            cpu_prev: cpu_times(),
            sys: System::new().expect("sysinfo: system"),
            disks: Disks::new_with_refreshed_list().expect("sysinfo: disks"),
            nets: Networks::new_with_refreshed_list().expect("sysinfo: networks"),
            tick: 0,
        }
    }

    fn sample(&mut self) -> Stats {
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
        // ponytail: รวมทุก interface อาจนับซ้ำกับ adapter เสมือน (VPN/Hyper-V); กรองเมื่อเลขเพี้ยนจริง
        let (net_down, net_up) = self
            .nets
            .iter()
            .fold((0, 0), |(d, u), (_, n)| (d + n.received(), u + n.transmitted()));

        let mut procs: Vec<Proc> = self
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
        let proc_count = procs.len();
        procs.sort_by(|a, b| b.mem.cmp(&a.mem));
        let top_mem = procs.iter().take(TOP).cloned().collect();
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        procs.truncate(TOP);

        Stats {
            cpu,
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            disk_used: disk_total - disk_free,
            disk_total,
            net_down,
            net_up,
            proc_count,
            top_cpu: procs,
            top_mem,
        }
    }
}

/// ปิด process ตาม pid — ต้องส่งชื่อที่ผู้ใช้เห็นตอนกดยืนยันมาด้วย
/// เพราะ Windows นำ pid กลับมาใช้ซ้ำ: ถ้าตัวเดิมปิดไปเองแล้วเลขตกเป็นของโปรแกรมอื่น จะไม่ปิดผิดตัว
#[tauri::command]
fn kill_process(pid: u32, name: String) -> Result<(), String> {
    if pid == std::process::id() {
        return Err("นี่คือตัว System Monitor เอง ปิดหน้าต่างแทน".into());
    }
    let mut sys = System::new().map_err(|e| e.to_string())?;
    let pid = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    let proc = sys.process(pid).ok_or("โปรแกรมนี้ปิดไปแล้ว")?;
    if proc.name().to_string_lossy() != name {
        return Err("เลข PID นี้กลายเป็นของโปรแกรมอื่นแล้ว ไม่ได้ปิดอะไร".into());
    }
    if proc.kill() {
        Ok(())
    } else {
        Err("Windows ไม่อนุญาตให้ปิดโปรแกรมนี้ (โปรแกรมระบบ หรือต้องใช้สิทธิ์ admin)".into())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            thread::spawn(move || {
                let mut sampler = Sampler::new();
                loop {
                    let _ = handle.emit("stats", sampler.sample());
                    thread::sleep(Duration::from_secs(1));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![kill_process])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kill_checks_name_then_kills() {
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null()).spawn().unwrap();
        let pid = child.id();
        assert!(kill_process(pid, "notepad.exe".into()).is_err(), "ชื่อไม่ตรงต้องไม่ปิด");
        assert!(child.try_wait().unwrap().is_none(), "ต้องยังรันอยู่");
        kill_process(pid, "PING.EXE".into()).unwrap();
        child.wait().unwrap();
        assert!(kill_process(pid, "PING.EXE".into()).is_err(), "ปิดไปแล้วต้อง error");
        assert!(kill_process(std::process::id(), "x".into()).is_err());
    }

    #[test]
    fn sample_reads_real_machine() {
        let mut s = Sampler::new();
        s.sample();
        thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let st = s.sample();
        assert!(st.mem_total > 0 && st.mem_used <= st.mem_total);
        assert!(st.disk_total > 0 && st.disk_used <= st.disk_total);
        assert!(st.cpu > 0.0 && st.cpu <= 100.0, "cpu = {}", st.cpu);
        assert!(st.proc_count > TOP && st.top_cpu.len() == TOP && st.top_mem.len() == TOP);
        assert!(st.top_mem[0].mem >= st.top_mem[1].mem && st.top_cpu[0].cpu >= st.top_cpu[1].cpu);
    }
}
