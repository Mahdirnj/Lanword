<p align="center">
  <img src="public/art/brand.png" width="92" alt="">
</p>
<h1 align="center">Lanword</h1>
<p align="center">
  Chat and share files on your local network, even when the internet is down.<br>
  <span dir="rtl">گفت‌وگو و انتقال فایل در شبکهٔ محلی، حتی وقتی اینترنت قطع است.</span>
</p>
<p align="center">
  <a href="https://github.com/Mahdirnj/Lanword/releases/latest"><strong>Download for Windows · x64 / x86</strong></a>
  · <a href="#english">English</a> · <a href="#persian">فارسی</a>
</p>

<p align="center">
  <img src="docs/images/inbox.png" width="34%" alt="Lanword inbox with unread chats, presence and pinned conversations">
  <img src="docs/images/conversation.png" width="45%" alt="Dark mode conversation with a quoted reply and a shared floor plan">
</p>

<a name="english"></a>

## English

Lanword is a Windows messenger for people on the same local network. Open it on two PCs, choose a display name on each, and your coworkers appear in the chat list. You can start a conversation without creating an account, sharing a phone number or setting up a server.

### Pick who gets the message

| When you need to… | Use |
| --- | --- |
| Send a floor plan to one colleague | **Direct chat** with delivery and read receipts. |
| Coordinate a project with a few people | **A room** with a shared conversation and a list of members. |
| Ask everyone on the network about a lost item | **Public chat**, visible to everyone running Lanword on that network. |
| Send the same update to several people and keep replies separate | **Broadcast**. Each recipient gets a private message. |

### Reply privately or create a room

<p align="center">
  <img src="docs/images/reply.gif" width="39%" alt="Opening a private chat and replying in light mode">
  <img src="docs/images/room.gif" width="42%" alt="Creating the Studio B demo room in dark mode, selecting three coworkers and sending the first message">
</p>

*Captured from the Lanword interface with simulated contacts and English sample messages.*

- **Find a conversation.** Filter unread chats, pin a room or search for a name. Inside a chat, search older messages and quote the one you’re answering.
- **Share files up to 4 GiB each.** Drag a file into the chat. The recipient can accept or decline it. An interrupted transfer can resume after the PCs reconnect.
- **Send later.** Schedule a message for a specific time. If Lanword is closed when it’s due, it processes the message the next time it opens.
- **Choose how you work.** Keep chats in tabs, separate windows or the main window. Switch between English and Persian, set the font size or let it follow the window size. In-app banners, Windows notifications and sounds have separate controls.

### Switch between light and dark

Open **Settings → Appearance** to preview a theme, pick an accent color and change the chat background. Choose **System** to follow Windows.

<p align="center">
  <img src="docs/images/themes.gif" width="84%" alt="Switching from light to dark and back, changing accent colors and trying dotted and grid backgrounds">
</p>

[View a still screenshot of the dark theme](docs/images/appearance.png)

### Get started

1. Open [Releases](https://github.com/Mahdirnj/Lanword/releases) and choose **x64** for 64-bit Windows or **x86** for 32-bit Windows. Use the **EXE** for a standard installation or **MSI** for Windows Installer deployment. Both include the offline WebView2 installer. For upgrades, keep the same architecture and installer format.
2. Connect the PCs to the same private IPv4 subnet. Open Lanword and save a display name on each one.
3. Select a coworker to chat. If the list stays empty, check **Settings → Network** and make sure Windows Firewall allows Lanword on your private network. The default ports are UDP `47382` for discovery and TCP `47383` for direct connections.

### What stays on your PC

Each PC stores its own chat history and outgoing queue in SQLite. Direct connections use Noise XX encryption. Local discovery broadcasts include your display name and presence, so use Lanword on a network you trust.

Received files go to `Downloads\Lanword` by default. Change the folder under **Settings → File transfer**. Use **Settings → History → Create backup** to copy your database and completed files. Keep the backup private because it includes your device identity key.

---

<a name="persian"></a>
<div dir="rtl">

## فارسی

Lanword پیام‌رسان ویندوز برای همکارانی است که به یک شبکهٔ محلی وصل‌اند. کافی است هر نفر برنامه را باز کند و نام نمایشی‌اش را بنویسد. نام همکاران در فهرست گفت‌وگوها پیدا می‌شود و می‌توانید همان‌جا پیام بفرستید. به ساخت حساب، شمارهٔ تلفن یا راه‌اندازی سرور نیازی ندارید.

### پیام را چه کسانی ببینند؟

- **گفت‌وگوی خصوصی** برای فرستادن فایل یا پیام به یک نفر است. رسیدها نشان می‌دهند پیام تحویل شده یا خوانده شده است.
- **اتاق گفت‌وگو** برای هماهنگی اعضای یک تیم است. اعضا پیام‌ها و پاسخ‌های یکدیگر را در همان اتاق می‌بینند.
- **گفت‌وگوی عمومی** برای همهٔ کسانی است که برنامه را در شبکهٔ محلی باز کرده‌اند.
- **پیام همگانی** وقتی به کار می‌آید که بخواهید یک متن را برای چند نفر بفرستید و پاسخ هر نفر را جداگانه در گفت‌وگوی خصوصی بگیرید.

### امکانات روزمره

- **پیدا کردن پیام‌ها** — گفت‌وگوهای مهم را سنجاق کنید، پیام‌های خوانده‌نشده را ببینید و در هر گفت‌وگو دنبال متن موردنظر بگردید.
- **انتقال فایل** — فایل را داخل چت بکشید. گیرنده می‌تواند آن را بپذیرد یا رد کند. سقف هر فایل ۴ گیبی‌بایت است و اگر ارتباط قطع شود، انتقال پس از اتصال دوباره از قسمت ذخیره‌شده ادامه پیدا می‌کند.
- **ارسال زمان‌بندی‌شده** — زمان ارسال را انتخاب کنید. اگر در آن ساعت برنامه بسته باشد، با باز شدن دوبارهٔ برنامه پیام برای ارسال پردازش می‌شود.
- **تنظیم ظاهر و اعلان‌ها** — چت‌ها را در پنجرهٔ اصلی، تب‌ها یا پنجره‌های جدا باز کنید. اندازهٔ نوشته‌ها و حباب‌ها را دستی تنظیم کنید یا به اندازهٔ پنجره بسپارید. اعلان داخل برنامه، اعلان ویندوز و صدا را هم می‌توانید جداگانه تنظیم کنید.

در [نمایش ساخت گروه](docs/images/room.gif) می‌بینید چطور سه همکار را انتخاب کنید و اولین پیام را در اتاق بفرستید. برای [تغییر تم روشن و تیره](docs/images/themes.gif) به **تنظیمات ← ظاهر** بروید. با انتخاب «سیستم»، تم برنامه با ویندوز هماهنگ می‌شود.

تصاویر و گیف‌ها از رابط برنامه با مخاطبان و گفت‌وگوهای نمونهٔ انگلیسی گرفته شده‌اند.

### شروع کار

۱. از [صفحهٔ انتشارها](https://github.com/Mahdirnj/Lanword/releases) برای ویندوز ۶۴ بیتی **x64** و برای ویندوز ۳۲ بیتی **x86** را انتخاب کنید. فایل **EXE** برای نصب معمولی و **MSI** برای نصب با Windows Installer است. هر دو بسته، نصب‌کنندهٔ آفلاین WebView2 را دارند. برای ارتقا همان معماری و قالب نصب قبلی را انتخاب کنید.

۲. سیستم‌ها را به یک زیرشبکهٔ خصوصی IPv4 وصل کنید. روی هر سیستم برنامه را باز کنید و نام نمایشی را ذخیره کنید.

۳. نام همکارتان را از فهرست انتخاب کنید. اگر فهرست خالی ماند، بخش **تنظیمات ← شبکه** و مجوز برنامه در فایروال شبکهٔ خصوصی ویندوز را بررسی کنید. در حالت پیش‌فرض، برنامه برای پیدا کردن همکاران از پورت `UDP 47382` و برای ارتباط مستقیم از `TCP 47383` استفاده می‌کند.

### تاریخچه و حریم خصوصی

هر سیستم تاریخچه و صف ارسال خودش را در SQLite نگه می‌دارد. ارتباط مستقیم با Noise XX رمزگذاری می‌شود. نام نمایشی و وضعیت حضور هنگام شناسایی کاربران در شبکه قابل مشاهده است، بنابراین از برنامه در شبکه‌ای مورد اعتماد استفاده کنید.

فایل‌های دریافتی به‌طور پیش‌فرض در پوشهٔ <bdi dir="ltr">Downloads\Lanword</bdi> ذخیره می‌شوند. مسیر را از **تنظیمات ← انتقال فایل** تغییر دهید. برای کپی گرفتن از پایگاه داده و فایل‌های کامل، از **تنظیمات ← تاریخچه ← ساخت نسخه پشتیبان** استفاده کنید. نسخهٔ پشتیبان کلید هویت دستگاه را هم دارد و باید در محل خصوصی نگهداری شود.

[سند قابلیت‌های پروژه](lanword-spec.fa.md)

</div>

<details>
<summary>Restore a backup · بازیابی نسخهٔ پشتیبان</summary>

Exit Lanword completely, including the tray icon. Move the current data folder to a safe location first. Recreate the folder at `%LOCALAPPDATA%\com.mahdi-pc.lanword` and copy in `lanword.sqlite3` and `files` from a completed backup. Keep the original PC offline while using its restored identity on another PC.

<div dir="rtl">

برنامه را از کنار ساعت ویندوز هم ببندید. پوشهٔ فعلی داده‌ها را در جای امنی نگه دارید. مسیر بالا را دوباره بسازید و فایل `lanword.sqlite3` و پوشهٔ `files` را از نسخهٔ پشتیبان کامل در آن کپی کنید. دو سیستم با یک هویت بازیابی‌شده نباید هم‌زمان در شبکه فعال باشند.

</div>
</details>

---

## Built with · فناوری‌ها

<p>
  <img src="https://skillicons.dev/icons?i=tauri,rust,react,ts,tailwind,vite,sqlite" alt="Tauri, Rust, React, TypeScript, Tailwind CSS, Vite and SQLite">
</p>

Tauri 2 · Rust · React 19 · TypeScript · Radix Themes · Tailwind CSS · Vite · SQLite

<details>
<summary>Development and releases · توسعه و انتشار</summary>

On Windows, install Node.js 22.12+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). From the repository root, run

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

| Task | Command |
| --- | --- |
| Check TypeScript and build the UI | `npm.cmd run build` |
| Run Rust tests | `cargo test --manifest-path src-tauri/Cargo.toml` |
| Run two test profiles on one PC | `npm.cmd run tauri build -- --debug --no-bundle`, then run `Lanword Local Test.cmd` |
| Build x64 EXE and MSI on x64 Windows | `npm.cmd run tauri build` |
| Build x86 EXE and MSI | `rustup target add i686-pc-windows-msvc`, then `npm.cmd run tauri build -- --target i686-pc-windows-msvc` |

For a release, bump the same numeric version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`. Update both lockfiles. When the version increases on `main`, [Windows release](.github/workflows/release.yml) builds all four Windows installers and attaches them to a GitHub Release tagged `v<version>`.

<div dir="rtl">

برای انتشار نسخهٔ جدید، شمارهٔ نسخه را در هر سه فایل بالا یکسان افزایش دهید و هر دو فایل قفل را به‌روز کنید. با ورود این تغییر به شاخهٔ اصلی، هر چهار فایل نصب ویندوز به‌صورت خودکار ساخته و در بخش انتشارهای گیت‌هاب قرار می‌گیرند.

</div>
</details>
