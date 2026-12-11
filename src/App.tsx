import { useEffect, useRef, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

type Proc = { pid: number; name: string; cpu: number; mem: number };
type Stats = {
  cpu: number;
  mem_used: number;
  mem_total: number;
  disk_used: number;
  disk_total: number;
  net_down: number;
  net_up: number;
  proc_count: number;
  top_cpu: Proc[];
  top_mem: Proc[];
};

const HISTORY = 60;
const GB = 1024 ** 3;
const MB = 1024 ** 2;

const gb = (b: number) => (b / GB).toFixed(1);
const size = (b: number) => (b >= GB ? `${gb(b)} GB` : `${(b / MB).toFixed(0)} MB`);
const rate = (b: number) => (b >= MB ? `${(b / MB).toFixed(1)} MB/s` : `${(b / 1024).toFixed(0)} KB/s`);

/**
 * กราฟเส้น 60 วินาที ค่า 0–100 (SVG ล้วน ไม่ใช้ chart lib)
 * SVG กว้างกว่ากรอบ 1 ช่อง จุดใหม่สุดจึงซ่อนอยู่เลยขอบขวา แล้วทั้ง SVG เลื่อนซ้าย 1 ช่องใน 1 วินาที (CSS)
 * กราฟจึงไหลต่อเนื่อง และเพราะเลื่อนทั้ง element (ไม่ใช่เส้นข้างใน) GPU ทำแทนการวาดใหม่ทุกเฟรม
 */
function Chart({ values, color, tick }: { values: number[]; color: string; tick: number }) {
  const x0 = HISTORY - values.length + 1; // จุดสุดท้ายอยู่ที่ x = HISTORY
  const pts = values.map((v, i) => `${x0 + i},${100 - v}`).join(" ");
  return (
    <div className="chart">
      <div className="plot">
        <svg key={tick} className="slide" viewBox={`0 0 ${HISTORY} 100`} preserveAspectRatio="none" aria-hidden="true">
        {[25, 50, 75].map((y) => (
          <line key={y} x1="0" x2={HISTORY} y1={y} y2={y} className="grid" />
        ))}
        {values.length > 1 && (
          <g>
            <polygon points={`${x0},100 ${pts} ${HISTORY},100`} fill={color} opacity="0.14" />
            <polyline points={pts} fill="none" stroke={color} strokeWidth="2" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
          </g>
        )}
        </svg>
      </div>
      <div className="axis" aria-hidden="true">
        <span>100%</span>
        <span>50%</span>
        <span>0%</span>
      </div>
    </div>
  );
}

function Card(p: { label: string; hint: string; value: string; sub: string; pct?: number; color: string }) {
  return (
    <section className="card" style={{ "--c": p.color } as CSSProperties} title={p.hint}>
      <h2>{p.label}</h2>
      <p className="value">{p.value}</p>
      <p className="sub">{p.sub}</p>
      {p.pct !== undefined && (
        <div className="bar">
          <div style={{ transform: `scaleX(${p.pct / 100})` }} />
        </div>
      )}
    </section>
  );
}

export default function App() {
  const [stats, setStats] = useState<Stats | null>(null);
  const [cpuHist, setCpuHist] = useState<number[]>([]);
  const [memHist, setMemHist] = useState<number[]>([]);
  const [tick, setTick] = useState(0);
  const [sortBy, setSortBy] = useState<"cpu" | "mem">("cpu");
  // ตอนเมาส์อยู่บนตาราง หยุดสลับแถวไว้ก่อน ไม่งั้นปุ่มปิดจะหนีเมาส์ทุกวินาที
  const [frozen, setFrozen] = useState<Proc[] | null>(null);
  const [target, setTarget] = useState<Proc | null>(null);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);

  const askKill = (p: Proc) => {
    setTarget(p);
    setError("");
    dialog.current?.showModal();
  };
  const kill = async () => {
    if (!target) return;
    try {
      await invoke("kill_process", { pid: target.pid, name: target.name });
      setFrozen(null);
      dialog.current?.close();
    } catch (e) {
      setError(String(e));
    }
  };

  useEffect(() => {
    const unlisten = listen<Stats>("stats", ({ payload: s }) => {
      setStats(s);
      setTick((t) => t + 1);
      // เก็บ 61 จุด: 60 ที่เห็น + 1 ที่กำลังเลื่อนเข้ามา
      setCpuHist((h) => [...h, s.cpu].slice(-HISTORY - 1));
      setMemHist((h) => [...h, (s.mem_used / s.mem_total) * 100].slice(-HISTORY - 1));
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  if (!stats) return <main className="loading">กำลังอ่านค่าเครื่อง…</main>;

  const memPct = (stats.mem_used / stats.mem_total) * 100;
  const diskPct = (stats.disk_used / stats.disk_total) * 100;
  const top = frozen ?? (sortBy === "cpu" ? stats.top_cpu : stats.top_mem);
  const max = Math.max(top[0]?.[sortBy] ?? 0, 1e-9);
  const meter = (p: Proc, col: "cpu" | "mem") =>
    col === sortBy ? ({ "--w": `${(p[col] / max) * 100}%` } as CSSProperties) : undefined;

  return (
    <main>
      <div className="cards">
        <Card
          label="CPU"
          hint="หน่วยประมวลผล: เปอร์เซ็นต์ที่ใช้อยู่ของทุก core รวมกัน"
          value={`${stats.cpu.toFixed(0)}%`}
          sub="ทุก core รวมกัน"
          pct={stats.cpu}
          color="var(--cyan)"
        />
        <Card
          label="RAM"
          hint="หน่วยความจำ: ที่ใช้อยู่ / ทั้งหมด ถ้าเกือบเต็มเครื่องจะช้าลง"
          value={`${gb(stats.mem_used)} / ${gb(stats.mem_total)} GB`}
          sub={`ใช้ไป ${memPct.toFixed(0)}%`}
          pct={memPct}
          color="var(--purple)"
        />
        <Card
          label="Disk"
          hint="พื้นที่เก็บข้อมูล: ที่ใช้ไป / ทั้งหมด รวมทุกไดรฟ์ (อัปเดตทุก 30 วินาที)"
          value={`${gb(stats.disk_used)} / ${gb(stats.disk_total)} GB`}
          sub={`รวมทุกไดรฟ์ · ใช้ไป ${diskPct.toFixed(0)}%`}
          pct={diskPct}
          color="var(--blue)"
        />
        <Card
          label="Network"
          hint="ความเร็วเน็ตขณะนี้ รวมทุก adapter: ↓ ดาวน์โหลด ↑ อัปโหลด"
          value={`↓ ${rate(stats.net_down)}`}
          sub={`↑ ${rate(stats.net_up)} อัปโหลด`}
          color="var(--green)"
        />
      </div>

      <div className="body">
        <div className="charts">
          <section className="panel">
            <h2>
              CPU <span>60 วินาทีล่าสุด</span>
              <b style={{ color: "var(--cyan)" }}>{stats.cpu.toFixed(0)}%</b>
            </h2>
            <Chart values={cpuHist} color="var(--cyan)" tick={tick} />
          </section>
          <section className="panel">
            <h2>
              RAM <span>60 วินาทีล่าสุด</span>
              <b style={{ color: "var(--purple)" }}>{memPct.toFixed(0)}%</b>
            </h2>
            <Chart values={memHist} color="var(--purple)" tick={tick} />
          </section>
        </div>

        <section className="panel procs">
          <h2>
            โปรแกรมที่ใช้เครื่องมากสุด <span>15 จาก {stats.proc_count}</span>
          </h2>
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>ชื่อ</th>
                  <th className="num">
                    <button onClick={() => (setSortBy("cpu"), setFrozen(null))} aria-pressed={sortBy === "cpu"} title="เรียงตามการใช้ CPU">
                      CPU %
                    </button>
                  </th>
                  <th className="num">
                    <button onClick={() => (setSortBy("mem"), setFrozen(null))} aria-pressed={sortBy === "mem"} title="เรียงตามการใช้แรม">
                      แรม
                    </button>
                  </th>
                  <th className="num" title="Process ID: เลขประจำตัวของโปรแกรมที่กำลังรัน">
                    PID
                  </th>
                  <th />
                </tr>
              </thead>
              <tbody onMouseEnter={() => setFrozen(top)} onMouseLeave={() => setFrozen(null)}>
                {top.map((p) => (
                  <tr key={p.pid}>
                    <td className="name" title={p.name}>{p.name}</td>
                    <td className="num" style={meter(p, "cpu")}>{p.cpu.toFixed(1)}</td>
                    <td className="num" style={meter(p, "mem")}>{size(p.mem)}</td>
                    <td className="num dim">{p.pid}</td>
                    <td className="act">
                      <button onClick={() => askKill(p)} aria-label={`ปิดโปรแกรม ${p.name}`} title="ปิดโปรแกรมนี้">
                        ✕
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="hint">
            {frozen
              ? "หยุดอัปเดตตารางชั่วคราวขณะเมาส์อยู่บนรายการ · กด ✕ เพื่อปิดโปรแกรม"
              : "CPU % คิดจากทั้งเครื่อง · กดหัวคอลัมน์เพื่อสลับการเรียง · ชี้ที่หัวข้อเพื่อดูคำอธิบาย"}
          </p>
        </section>
      </div>

      <dialog ref={dialog} onClose={() => setTarget(null)}>
        <h3>ปิดโปรแกรมนี้?</h3>
        <p>
          <b>{target?.name}</b> <span className="dim">PID {target?.pid}</span>
        </p>
        <p className="dim">โปรแกรมจะถูกปิดทันที งานที่ยังไม่ได้บันทึกในโปรแกรมนั้นจะหาย</p>
        {error && <p className="error" role="alert">{error}</p>}
        <div className="actions">
          <button autoFocus onClick={() => dialog.current?.close()}>ยกเลิก</button>
          <button className="danger" onClick={kill}>ปิดโปรแกรม</button>
        </div>
      </dialog>
    </main>
  );
}
