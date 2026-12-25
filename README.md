# مسنجر

پایه پیام‌رسان شبکه محلی ویندوز با Tauri 2، Rust، React، TypeScript و Radix Themes.

## اجرا در ترمینال VS Code

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

برای بررسی TypeScript و ساخت رابط، `npm.cmd run build` را اجرا کنید. برای ساخت فایل اجرایی، `npm.cmd run tauri build -- --no-bundle` را اجرا کنید.

- `src/app/` رابط اصلی برنامه
- `src-tauri/src/` کد Rust
- `src-tauri/capabilities/` مجوزهای Tauri

[سند قابلیت‌های پروژه](lan-messenger-spec.fa.md)
