# Orbit

## Build policy: NO BUNDLE ONLY

Repository นี้กำหนดให้ build release แบบ **no bundle เท่านั้น**

- ห้ามใช้ `npx tauri build` แบบปกติสำหรับ release build ของ repo นี้
- ห้ามสร้าง NSIS/MSI installer เว้นแต่มีการเปลี่ยน policy นี้อย่างชัดเจน
- `src-tauri/tauri.conf.json` ตั้ง `bundle.active = false` ไว้เป็นค่าเริ่มต้นของ repo
- คำสั่งมาตรฐานสำหรับ release คือ `npm run build:release`

### วิธี build release ที่ถูกต้องบน Windows

Orbit ใช้ Rust MSVC toolchain ดังนั้น shell ที่ build ต้องมองเห็น `cl.exe` และ `link.exe`

วิธีที่แนะนำ:

1. เปิด **Developer PowerShell for VS 2022** หรือ **Developer Command Prompt for VS 2022**
2. เข้า repo `D:\Orbit`
3. ตรวจ toolchain:

```powershell
where.exe cl.exe
where.exe link.exe
```

4. Build release แบบ no bundle:

```powershell
npm run build:release
```

คำสั่งตรงที่เทียบเท่ากันคือ:

```powershell
npx tauri build --no-bundle
```

ผลลัพธ์ executable หลัก:

```text
D:\Orbit\src-tauri\target\release\Orbit.exe
```

ถ้าใช้ PowerShell ปกติแล้วหา `cl.exe` หรือ `link.exe` ไม่เจอ ให้เปิด Developer PowerShell/Command Prompt ก่อน build แทนการ build ต่อใน environment ที่ไม่ครบ

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
