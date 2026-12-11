# System Monitor

แอป desktop (Windows) ดู CPU, RAM, disk, network และ process แบบสด — Tauri 2 + React + TypeScript

```
src-tauri/src/lib.rs   Rust: อ่านค่าเครื่องด้วย sysinfo ทุก 1 วิ แล้ว emit event "stats"
src/App.tsx            React: listen("stats") → ตัวเลข, กราฟ SVG 60 วิ, ตาราง process
src/App.css            สไตล์ทั้งหมด
```

## คำสั่ง

```powershell
npm run tauri dev      # เปิดแอปโหมดพัฒนา (แก้โค้ดแล้ว reload เอง)
npm run tauri build    # build ตัวติดตั้ง → src-tauri/target/release/bundle/nsis/
cd src-tauri; cargo test   # ทดสอบการอ่านค่าเครื่อง + การปิด process (ปิด ping ทดลองจริง)
npm run tauri icon app-icon.svg   # สร้างไอคอนทุกขนาดใหม่หลังแก้ app-icon.svg
```

## สิ่งที่ดาวน์โหลดมา และช่วยเรื่องอะไร

| ของ | มาจาก | ช่วยเรื่อง |
|---|---|---|
| `create-tauri-app` | npm (ทีม Tauri) | สร้างโครงโปรเจกต์ครั้งแรก ใช้ครั้งเดียว ไม่ติดอยู่ในโปรเจกต์ |
| `tauri` (crate) + `@tauri-apps/cli` | crates.io / npm | ตัวแอป desktop: เปิดหน้าต่าง, ห่อหน้าเว็บ, build ตัวติดตั้ง |
| `@tauri-apps/api` | npm | ให้ React รับ event จากฝั่ง Rust |
| `sysinfo` | crates.io | อ่าน CPU, RAM, disk, network, process จาก Windows |
| `serde`, `serde_json` | crates.io | แปลง struct ของ Rust เป็น JSON ส่งให้หน้าเว็บ |
| `react`, `react-dom` | npm | หน้าจอ |
| `vite`, `@vitejs/plugin-react`, `typescript` | npm | dev server และ build หน้าเว็บ |
| NSIS | GitHub ของทีม Tauri (ดาวน์โหลดอัตโนมัติตอน build ครั้งแรก) | เครื่องมือห่อแอปเป็นไฟล์ติดตั้ง `-setup.exe` |

ไม่ได้ใช้ chart library, UI kit, skill ภายนอก หรือ repo ของคนอื่น

## หมายเหตุ

CPU รวมอ่านจาก `GetSystemTimes` ของ Windows โดยตรง ไม่ผ่าน `sysinfo` เพราะ `sysinfo` ใช้ PDH counter ชื่ออังกฤษ ซึ่งเครื่องที่พัฒนาลงทะเบียนเสีย (error `c0000bb8`) ทำให้ได้ 0% ตลอด — CPU ราย process ไม่ได้รับผลกระทบ

## ตัวเลขที่วัดได้ (โหมดพัฒนา, 30–40 วินาที, เครื่อง 12 core)

| | CPU ของทั้งเครื่อง | แรม |
|---|---|---|
| ฝั่ง Rust (`system-monitor.exe`) | 0.19% | 6–34 MB |
| ทั้งแอปรวม WebView2 ก่อนใส่ animation | 0.30% | 214 MB |
| ทั้งแอปรวม WebView2 หลังใส่ animation | 0.88% | 269 MB |
| **release build** รวม WebView2 (60 วินาที) | 0.81% | 229 MB |

ขนาดไฟล์: ตัวแอป 4.3 MB, ตัวติดตั้ง 1.4 MB

แรมส่วนใหญ่เป็นของ WebView2 (GPU process ราว 140 MB) ซึ่งเป็นต้นทุนคงที่ของ Tauri เกณฑ์ "แรม < 100 MB" ในร่างเดิมจึงผ่านได้เฉพาะเมื่อนับแค่ฝั่ง Rust

## แผน

- [x] v0.1 — ตัวเลข + กราฟ CPU/RAM 60 วิ, disk, network, ตาราง process 15 อันดับ (เรียงตาม CPU / Memory)
- [x] v0.1 ปรับ — กราฟเลื่อนต่อเนื่อง, title bar มืด, คำอธิบายสั้นในจอ, Rust ส่งเฉพาะ 15 อันดับที่แสดง
- [ ] v0.1 วัดผล — เปิดทิ้งไว้ 1 ชม. ด้วย release build: CPU ตอนว่าง < 2%, แรม (ดูหมายเหตุ)
- [x] v0.2 — ปุ่ม ✕ ปิดโปรแกรม พร้อมกล่องยืนยัน (ตรวจชื่อซ้ำก่อนปิด กัน PID ถูกนำกลับมาใช้; ตารางหยุดสลับแถวขณะเมาส์อยู่บนรายการ)
- [x] v0.2 — ไอคอนแอป, ตัวติดตั้ง NSIS
- [ ] GIF สาธิต (ต้องอัดหน้าจอเอง)
- [ ] ลองติดตั้งจาก `-setup.exe` จริงบนเครื่องอื่น (ตัวติดตั้งยังไม่ได้เซ็นลายเซ็น Windows SmartScreen จะเตือน)
- [ ] ภายหลัง (เมื่อจำเป็นจริง) — กรอง adapter เครือข่ายเสมือน, แยกโค้ดอ่านค่าเครื่องเป็น crate ให้ client agent
