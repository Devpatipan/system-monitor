import { useEffect, useRef, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { TEXT, type Lang } from "./i18n";
import "./App.css";

// หนึ่งแถวในตาราง: process เดียว หรือทุกตัวที่ชื่อเดียวกันรวมกัน (count > 1)
type Row = { pid: number; name: string; count: number; cpu: number; mem: number; critical: boolean };
type Tops = { proc_count: number; match_count: number; top_cpu: Row[]; top_mem: Row[] };
type Stats = Tops & {
  cpu: number;
  mem_used: number;
  mem_total: number;
  disk_used: number;
  disk_total: number;
  net_down: number;
  net_up: number;
};
type View = { filter: string; group: boolean };

const HISTORY = 60;
const GB = 1024 ** 3;
const MB = 1024 ** 2;

const gb = (b: number) => (b / GB).toFixed(1);
const size = (b: number) => (b >= GB ? `${gb(b)} GB` : `${(b / MB).toFixed(0)} MB`);
const rate = (b: number) => (b >= MB ? `${(b / MB).toFixed(1)} MB/s` : `${(b / 1024).toFixed(0)} KB/s`);
const keyOf = (r: Row) => (r.count > 1 ? r.name.toLowerCase() : `${r.pid}`);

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
  const [lang, setLang] = useState<Lang>(
    () => (localStorage.getItem("lang") as Lang | null) ?? (navigator.language.startsWith("th") ? "th" : "en"),
  );
  const t = TEXT[lang];
  const [stats, setStats] = useState<Stats | null>(null);
  const [tops, setTops] = useState<Tops | null>(null);
  const [fatal, setFatal] = useState("");
  const [cpuHist, setCpuHist] = useState<number[]>([]);
  const [memHist, setMemHist] = useState<number[]>([]);
  const [tick, setTick] = useState(0);
  const [sortBy, setSortBy] = useState<"cpu" | "mem">("cpu");
  const [view, setView] = useState<View>({ filter: "", group: true });
  // ตอนเมาส์อยู่บนตาราง ตรึงลำดับแถวไว้ (ตัวเลขยังอัปเดต) ไม่งั้นปุ่มปิดจะหนีเมาส์ทุกวินาที
  const [frozen, setFrozen] = useState<Row[] | null>(null);
  const [target, setTarget] = useState<Row | null>(null);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    localStorage.setItem("lang", lang);
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    const offStats = listen<Stats>("stats", ({ payload: s }) => {
      setStats(s);
      setTops(s);
      setTick((n) => n + 1);
      // เก็บ 61 จุด: 60 ที่เห็น + 1 ที่กำลังเลื่อนเข้ามา
      setCpuHist((h) => [...h, s.cpu].slice(-HISTORY - 1));
      setMemHist((h) => [...h, (s.mem_used / s.mem_total) * 100].slice(-HISTORY - 1));
    });
    const offError = listen<string>("stats_error", ({ payload }) => setFatal(payload));
    return () => {
      offStats.then((f) => f());
      offError.then((f) => f());
    };
  }, []);

  // บอกฝั่ง Rust ว่าจะดูอะไร แล้วได้ตารางใหม่กลับมาทันที ไม่ต้องรอรอบถัดไป
  useEffect(() => {
    invoke<Tops>("set_view", { view }).then((r) => {
      setTops(r);
      setFrozen(null);
    });
  }, [view]);

  const askKill = (r: Row) => {
    setTarget(r);
    setError("");
    dialog.current?.showModal();
  };
  const kill = async () => {
    if (!target) return;
    try {
      if (target.count > 1) await invoke("kill_group", { name: target.name });
      else await invoke("kill_process", { pid: target.pid, name: target.name });
      setFrozen(null);
      dialog.current?.close();
    } catch (e) {
      setError(t.killError[String(e)] ?? String(e));
    }
  };

  if (fatal) {
    return (
      <main className="loading" role="alert">
        <p>{t.fatal}</p>
        <p className="dim">{fatal}</p>
      </main>
    );
  }
  if (!stats || !tops) return <main className="loading">{t.loading}</main>;

  const memPct = (stats.mem_used / stats.mem_total) * 100;
  const diskPct = (stats.disk_used / stats.disk_total) * 100;
  const latest = sortBy === "cpu" ? tops.top_cpu : tops.top_mem;
  // แถวที่ตรึงไว้: คงลำดับเดิม แต่ใช้ตัวเลขล่าสุดถ้ายังอยู่ในรายการ
  const rows = frozen ? frozen.map((f) => latest.find((r) => keyOf(r) === keyOf(f)) ?? f) : latest;
  const max = Math.max(...rows.map((r) => r[sortBy]), 1e-9);
  const meter = (r: Row, col: "cpu" | "mem") =>
    col === sortBy ? ({ "--w": `${(r[col] / max) * 100}%` } as CSSProperties) : undefined;
  const sort = (col: "cpu" | "mem") => {
    setSortBy(col);
    setFrozen(null);
  };

  return (
    <main>
      <div className="cards">
        <Card label="CPU" hint={t.cpuHint} value={`${stats.cpu.toFixed(0)}%`} sub={t.cpuSub} pct={stats.cpu} color="var(--cyan)" />
        <Card
          label="RAM"
          hint={t.ramHint}
          value={`${gb(stats.mem_used)} / ${gb(stats.mem_total)} GB`}
          sub={t.used(memPct)}
          pct={memPct}
          color="var(--purple)"
        />
        <Card
          label="Disk"
          hint={t.diskHint}
          value={`${gb(stats.disk_used)} / ${gb(stats.disk_total)} GB`}
          sub={`${t.allDrives} · ${t.used(diskPct)}`}
          pct={diskPct}
          color="var(--blue)"
        />
        <Card
          label="Network"
          hint={t.netHint}
          value={`↓ ${rate(stats.net_down)}`}
          sub={`↑ ${rate(stats.net_up)} ${t.upload}`}
          color="var(--green)"
        />
      </div>

      <div className="body">
        <div className="charts">
          <section className="panel">
            <h2>
              CPU <span>{t.last60}</span>
              <b style={{ color: "var(--cyan)" }}>{stats.cpu.toFixed(0)}%</b>
            </h2>
            <Chart values={cpuHist} color="var(--cyan)" tick={tick} />
          </section>
          <section className="panel">
            <h2>
              RAM <span>{t.last60}</span>
              <b style={{ color: "var(--purple)" }}>{memPct.toFixed(0)}%</b>
            </h2>
            <Chart values={memHist} color="var(--purple)" tick={tick} />
          </section>
        </div>

        <section className="panel procs">
          <h2>
            {t.procTitle} <span>{t.showing(rows.length, tops.match_count)}</span>
          </h2>
          <div className="tools">
            <input
              type="search"
              value={view.filter}
              onChange={(e) => setView({ ...view, filter: e.target.value })}
              placeholder={t.search}
              aria-label={t.search}
              spellCheck={false}
            />
            <label title={t.groupHint}>
              <input type="checkbox" checked={view.group} onChange={(e) => setView({ ...view, group: e.target.checked })} />
              {t.group}
            </label>
          </div>
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>{t.name}</th>
                  <th className="num">
                    <button onClick={() => sort("cpu")} aria-pressed={sortBy === "cpu"} title={t.sortCpu}>
                      CPU %
                    </button>
                  </th>
                  <th className="num">
                    <button onClick={() => sort("mem")} aria-pressed={sortBy === "mem"} title={t.sortMem}>
                      {t.mem}
                    </button>
                  </th>
                  <th className="num" title={t.pidHint}>
                    PID
                  </th>
                  <th />
                </tr>
              </thead>
              <tbody onMouseEnter={() => setFrozen(rows)} onMouseLeave={() => setFrozen(null)}>
                {rows.map((r) => (
                  <tr key={keyOf(r)}>
                    <td className="name" title={r.name}>
                      {r.name}
                    </td>
                    <td className="num" style={meter(r, "cpu")}>
                      {r.cpu.toFixed(1)}
                    </td>
                    <td className="num" style={meter(r, "mem")}>
                      {size(r.mem)}
                    </td>
                    <td className="num dim" title={r.count > 1 ? t.countHint(r.count) : undefined}>
                      {r.count > 1 ? `×${r.count}` : r.pid}
                    </td>
                    <td className="act">
                      {r.critical ? (
                        <span title={t.criticalHint} aria-label={t.criticalHint} role="img">
                          🔒
                        </span>
                      ) : (
                        <button onClick={() => askKill(r)} aria-label={t.killLabel(r.name)} title={t.killTitle}>
                          ✕
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {rows.length === 0 && <p className="empty">{t.noMatch}</p>}
          </div>
          <p className="hint">
            <span>{frozen ? t.hintFrozen : t.hint}</span>
            <button onClick={() => setLang(lang === "th" ? "en" : "th")} title={t.switchLang}>
              {lang === "th" ? "EN" : "ไทย"}
            </button>
          </p>
        </section>
      </div>

      <dialog ref={dialog} onClose={() => setTarget(null)}>
        <h3>{target && target.count > 1 ? t.confirmGroup(target.count) : t.confirmOne}</h3>
        <p>
          <b>{target?.name}</b>{" "}
          <span className="dim">{target && (target.count > 1 ? t.countHint(target.count) : `PID ${target.pid}`)}</span>
        </p>
        <p className="dim">{t.confirmWarn}</p>
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <div className="actions">
          <button autoFocus onClick={() => dialog.current?.close()}>
            {t.cancel}
          </button>
          <button className="danger" onClick={kill}>
            {t.confirmButton}
          </button>
        </div>
      </dialog>
    </main>
  );
}
