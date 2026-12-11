# System Monitor

A small Windows desktop app that shows live CPU, RAM, disk, network and the top processes, and lets you end a process. Built with Tauri 2 (Rust) + React + TypeScript. The interface is in Thai.

แอป desktop สำหรับ Windows ดูการใช้ CPU, RAM, disk, network และโปรแกรมที่กินเครื่องมากสุดแบบสด พร้อมปุ่มปิดโปรแกรม

![หน้าจอ System Monitor](docs/screenshot.png)

## ทำอะไรได้

- **CPU และ RAM** ตัวเลขปัจจุบันและกราฟย้อนหลัง 60 วินาที อัปเดตทุก 1 วินาที
- **Disk** พื้นที่ที่ใช้ไปและทั้งหมด รวมทุกไดรฟ์ (อัปเดตทุก 30 วินาที)
- **Network** ความเร็วดาวน์โหลดและอัปโหลดขณะนี้ รวมทุก adapter
- **ตารางโปรแกรม** 15 อันดับที่ใช้เครื่องมากสุด กดหัวคอลัมน์เพื่อสลับเรียงตาม CPU หรือแรม
- **ปิดโปรแกรม** กด ✕ ท้ายแถว แล้วยืนยันในกล่องที่ขึ้นมา

## ความต้องการของระบบ

- Windows 10 หรือ 11 แบบ 64-bit (ไม่รองรับ macOS และ Linux)
- Microsoft Edge WebView2 Runtime — Windows 11 มีมาให้แล้ว ถ้าเครื่อง Windows 10 ยังไม่มี ดาวน์โหลดได้จาก[หน้า WebView2 ของ Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/)

## ติดตั้ง

ตอนนี้ยังไม่มีไฟล์ติดตั้งให้ดาวน์โหลด ต้อง build เองจากซอร์สโค้ด

สิ่งที่ต้องมีในเครื่องก่อน:

1. [Node.js](https://nodejs.org/) รุ่น 20 ขึ้นไป
2. [Rust](https://rustup.rs/) รุ่น stable (toolchain `x86_64-pc-windows-msvc`)
3. [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) โดยเลือก workload "Desktop development with C++"

จากนั้น:

```powershell
git clone https://github.com/Devpatipan/system-monitor.git
cd system-monitor
npm install
npm run tauri build
```

build ครั้งแรกใช้เวลาหลายนาที เมื่อเสร็จจะได้

- ตัวติดตั้ง: `src-tauri\target\release\bundle\nsis\System Monitor_0.1.0_x64-setup.exe` (ราว 1.4 MB)
- ตัวแอปที่รันได้เลยโดยไม่ต้องติดตั้ง: `src-tauri\target\release\system-monitor.exe` (ราว 4.3 MB)

ตัวติดตั้งไม่ได้เซ็นลายเซ็นดิจิทัล Windows SmartScreen จะขึ้นคำเตือนตอนเปิด ให้กด "More info" แล้ว "Run anyway"

## วิธีใช้

- เปิดแอปแล้วข้อมูลจะเริ่มขึ้นเองภายใน 1–2 วินาที ไม่ต้องตั้งค่าอะไร
- เอาเมาส์ชี้ที่การ์ดด้านบนหรือหัวคอลัมน์ จะมีคำอธิบายว่าค่านั้นคืออะไร
- กดหัวคอลัมน์ **CPU %** หรือ **แรม** เพื่อสลับการเรียงตาราง
- ขณะเมาส์อยู่บนรายการ ตารางจะหยุดสลับแถวชั่วคราว เพื่อให้กดปุ่ม ✕ ได้ไม่พลาด
- กด **✕** แล้วกด **ปิดโปรแกรม** ในกล่องยืนยัน โปรแกรมนั้นจะถูกปิดทันที

## ข้อควรรู้ก่อนใช้

- **การปิดโปรแกรมเป็นการบังคับปิด** โปรแกรมนั้นไม่มีโอกาสถามให้บันทึกงาน งานที่ยังไม่ได้บันทึกจะหาย
- **โปรแกรมระบบบางตัวปิดไม่ได้** Windows จะปฏิเสธ และแอปจะแจ้งในกล่องยืนยัน ถ้าต้องการปิดโปรแกรมที่ใช้สิทธิ์สูงกว่า ต้องเปิดแอปนี้แบบ Run as administrator
- **CPU % ของแต่ละโปรแกรมคิดจากทั้งเครื่อง** (ทุก core เต็ม = 100%) แบบเดียวกับ Task Manager
- **ตัวเลข network รวมทุก adapter** ถ้าใช้ VPN หรือ adapter เสมือน ตัวเลขอาจถูกนับซ้ำ
- **ตัวเลข disk รวมทุกไดรฟ์** ไม่ได้แยกรายไดรฟ์
- ยังไม่มี: ประวัติย้อนหลังเกิน 60 วินาที, การแจ้งเตือน, GPU, ค้นหาโปรแกรม, ดูเกิน 15 อันดับ

## ความเป็นส่วนตัว

แอปอ่านข้อมูลจากเครื่องของคุณแล้วแสดงผลเท่านั้น โค้ดของแอปไม่ส่งข้อมูลออกไปที่ไหน ไม่เรียกอินเทอร์เน็ต ไม่เขียนไฟล์ และไม่มี telemetry

## การใช้ทรัพยากรของตัวแอปเอง

วัดจาก release build บนเครื่อง 12 core เป็นเวลา 60 วินาที

| | CPU ของทั้งเครื่อง | แรม |
|---|---|---|
| ฝั่ง Rust (`system-monitor.exe`) | ราว 0.2% | 6–34 MB |
| ทั้งแอป รวม WebView2 | 0.81% | 229 MB |

แรมส่วนใหญ่เป็นของ WebView2 ซึ่งเป็นตัวแสดงหน้าจอที่ Tauri ใช้ ถ้าต้องการให้เบาลงอีก ปิดการเลื่อนของกราฟได้โดยลบบรรทัด `.slide { animation: ... }` ใน `src/App.css`

## สำหรับนักพัฒนา

```powershell
npm run tauri dev                  # เปิดแอปโหมดพัฒนา แก้โค้ดแล้ว reload เอง
npm run tauri build                # build ตัวแอปและตัวติดตั้ง
cd src-tauri; cargo test           # test ฝั่ง Rust (จะสร้างและปิด process ping ทดลองจริง)
npm run tauri icon app-icon.svg    # สร้างไอคอนทุกขนาดใหม่หลังแก้ app-icon.svg
```

โครงสร้างโค้ด:

```
src-tauri/src/lib.rs   Rust: อ่านค่าเครื่องทุก 1 วินาที แล้วส่ง event "stats" ให้หน้าจอ และคำสั่ง kill_process
src/App.tsx            React: รับ event "stats" แล้วแสดงตัวเลข กราฟ SVG ตาราง และกล่องยืนยัน
src/App.css            สไตล์ทั้งหมด
app-icon.svg           ต้นฉบับไอคอน
```

ข้อมูลไหลทางเดียว: thread ฝั่ง Rust อ่านค่าเครื่อง → ส่ง event `stats` (JSON ก้อนเดียว) → React วาดใหม่ หน้าจอเรียกกลับไปฝั่ง Rust แค่คำสั่งเดียวคือ `kill_process`

รายละเอียดที่ควรรู้:

- CPU รวมอ่านจาก `GetSystemTimes` ของ Windows โดยตรง ไม่ผ่าน `sysinfo` เพราะ `sysinfo` อ่านผ่าน PDH counter ซึ่งบางเครื่องลงทะเบียนเสีย (error `c0000bb8`) แล้วได้ 0% ตลอด ส่วน CPU ของแต่ละโปรแกรมยังใช้ `sysinfo` ตามปกติ
- `kill_process` รับทั้ง PID และชื่อโปรแกรม แล้วตรวจว่ายังตรงกันก่อนปิด เพราะ Windows นำ PID กลับมาใช้ซ้ำ
- กราฟวาดด้วย SVG เอง ไม่ใช้ chart library กล่องยืนยันใช้ `<dialog>` ของเบราว์เซอร์

ไลบรารีที่ใช้:

| ไลบรารี | ใช้ทำอะไร |
|---|---|
| `tauri`, `@tauri-apps/cli`, `@tauri-apps/api` | ตัวแอป desktop หน้าต่าง การสื่อสาร Rust กับหน้าจอ และการ build ตัวติดตั้ง |
| `sysinfo` | อ่าน RAM, disk, network และ process |
| `serde`, `serde_json` | แปลงข้อมูล Rust เป็น JSON |
| `react`, `react-dom` | หน้าจอ |
| `vite`, `typescript` | dev server และ build หน้าจอ |

## แผนต่อไป

- [ ] ปล่อยไฟล์ติดตั้งใน GitHub Releases
- [ ] ทดสอบแบบเปิดทิ้งไว้นาน ๆ และบนเครื่องอื่น
- [ ] กรอง adapter เครือข่ายเสมือน
- [ ] GIF สาธิต

## License

[MIT](LICENSE) — นำไปใช้ แก้ไข และแจกจ่ายต่อได้ โดยคงข้อความลิขสิทธิ์ไว้ แอปนี้ให้ใช้ตามสภาพ ไม่มีการรับประกัน
