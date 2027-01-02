<div dir="rtl" lang="fa">

<p align="center"><img src="crates/revayat-cli/assets/Logo.png" width="240" alt="Revayat Novel"></p>

<h1 align="center">‏⁧روایت · Revayat Novel⁩</h1>

<div align="center">

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Revayat-Novel-Skill/ci.yml?style=flat-square&label=CI)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml)
[![Workspace function coverage](https://kiarosama.github.io/Revayat-Novel-Skill/coverage.svg)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Revayat-Novel-Skill/gitleaks.yml?style=flat-square&label=Gitleaks)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/gitleaks.yml)
[![License](https://img.shields.io/github/license/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=4f46e5)](LICENSE)
[![Latest Git tag](https://img.shields.io/github/v/tag/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=7c3aed&label=Version)](https://github.com/KiaroSama/Revayat-Novel-Skill/tags)
[![Rust 1.101.0](https://img.shields.io/badge/Rust-1.101.0-8b5cf6?style=flat-square)](#installation)
[![64-bit Windows and Linux](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%2864--bit%29-0891b2?style=flat-square)](#installation)
[![Plugin formats](https://img.shields.io/badge/Plugins-multi--host-0284c7?style=flat-square)](#plugin-formats)
[![Bundled Vazirmatn v33.003](https://img.shields.io/badge/Font-Vazirmatn%20v33.003-059669?style=flat-square)](#vazirmatn-font)
[![Six-stage multi-agent workflow](https://img.shields.io/badge/Workflow-6--stage%20multi--agent-d97706?style=flat-square)](#six-stage-workflow)
[![Repository size](https://img.shields.io/github/repo-size/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=ca8a04)](#repository-layout)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-ea580c?style=flat-square)](#architecture)
[![Seven bundled skills](https://img.shields.io/badge/Skills-7%20bundled-65a30d?style=flat-square)](skills/README.md)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a)](#donate)

</div>

‏⁧**کتاب را کامل به فارسی ترجمه کنید و فایل وردی بگیرید که ناشر بتواند روی آن کار کند.**⁩

‏⁧روایت برای ترجمهٔ کتاب و رمان دنباله‌دار طراحی شده است. ورودی آن می‌تواند فایل `PDF`، `EPUB`، `DOCX`، متن ساده یا نشانی وب باشد. روایت صفحه‌های اسکن‌شده را هم می‌پذیرد، اندازهٔ تصویر را در صورت مشخص‌بودن حفظ می‌کند و واژه‌نامه‌ای مشترک در اختیار مترجم می‌گذارد تا نام‌ها از فصلی به فصل دیگر عوض نشوند. برای رمان اینترنتی می‌توانید نشانی یک فصل، پوشهٔ فصل‌های ذخیره‌شده به صورت `HTML` یا فایل آمادهٔ `EPUB` را بدهید. [راهنمای ورود رمان اینترنتی](skills/revayat-novel/references/web-novels.md) توضیح می‌دهد چطور نسخهٔ مبدأ را نگه دارید و کار نیمه‌تمام را از سر بگیرید.⁩

<div align="left"><a href="README.md">English</a></div>

<a id="installation"></a>

## ‏⁧نصب⁩

‏⁧فایل اجرایی `revayat-novel` برای ویندوز و لینوکس ۶۴ بیتی، روی پردازنده‌های `x64` و `arm64`، ساخته می‌شود. نصب افزونه جای نصب فایل اجرایی را نمی‌گیرد. اگر در [انتشارها](https://github.com/KiaroSama/Revayat-Novel-Skill/releases) بستهٔ امضاشده‌ای برای دستگاه شما هست، طبق راهنمای همان انتشار پیش بروید. اگر از روی کد می‌سازید، `Rust 1.101.0` را با [rustup](https://rustup.rs/) نصب کنید. در لینوکس به ابزارهای ساخت بومی و در ویندوز به ابزارهای ساخت ویژوال استودیو با مؤلفهٔ `C++` و `Windows SDK` نیاز دارید. ممکن است وابستگی‌های ارتباط رمزنگاری‌شده به `CMake` هم نیاز داشته باشند.⁩

‏⁧در لینوکس، از پوشهٔ اصلی مخزن اجرا کنید:⁩

```bash
cargo build --release --locked --bin revayat-novel
install -Dm755 target/release/revayat-novel bin/revayat-novel
./bin/revayat-novel doctor --json
./bin/revayat-novel install --agent claude --scope project --path "/path/to/project"
```

‏⁧در ویندوز، از پوشهٔ اصلی مخزن و در `PowerShell 7` اجرا کنید:⁩

```powershell
cargo build --release --locked --bin revayat-novel
New-Item -ItemType Directory -Force bin | Out-Null
Copy-Item target/release/revayat-novel.exe bin
.\bin\revayat-novel.exe doctor --json
.\bin\revayat-novel.exe install --agent claude --scope project --path 'C:\work\my project'
```

‏⁧پوشهٔ پروژه باید از قبل وجود داشته باشد. نصب‌کننده از `claude`، `kiro`، `codex`، `cursor`، `cline`، `hermes`، `opencode` و `antigravity` پشتیبانی می‌کند. گزینهٔ `--agent all` فقط در پوشه‌های موجود عامل‌ها نصب می‌کند. برای نصب در حساب کاربری از `--scope user` استفاده کنید و برای بررسی نصب، همان دستور را با `--status` اجرا کنید. نصب‌کننده اسکیل کتاب، قلم‌ها و فایل اجرایی را کپی می‌کند و هنگام جایگزینی با `--force` نسخهٔ پیشین را نگه می‌دارد. اگر عامل فایل اجرایی را پیدا نکرد، پوشهٔ مناسب `bin/` را به `PATH` اضافه کنید.⁩

‏⁧دستور `doctor --json` معماری ساخت، وضعیت قلم‌ها و فایل‌های افزونه و ابزارهای اختیاری را گزارش می‌کند. برای بررسی قلم‌ها، راهنماها و مانیفست‌های افزونه، از ریشهٔ مخزن دستور `revayat-novel doctor --verify-package --root .` را اجرا کنید. اگر بسته ناقص باشد، کد خروج غیرصفر است. نبودن ابزارهای اختیاری باعث رد بسته نمی‌شود. برای بازشناسی متن اسکن، `Tesseract` را با بسته‌های زبان انگلیسی (`eng`) و فارسی (`fas`) نصب کنید.⁩

‏⁧برای بازبینی ظاهر سند، برنامه ابتدا `LibreOffice` و سپس در ویندوز مایکروسافت ورد را بررسی می‌کند. برای `LibreOffice` از مسیر نصب استاندارد توزیع لینوکس، پوشه‌های `C:\Program Files` یا `C:\Program Files (x86)` در ویندوز و `/Applications` در مک استفاده کنید. برنامه نسخه‌های قابل‌حمل یا نصب‌شده در مسیرهای دیگر را برای رندر اجرا نمی‌کند. بدون این ابزارها هم می‌توانید از بخش‌های دیگر برنامه استفاده کنید.⁩

## انتخاب پردازنده

حالت پیش‌فرض `--device cpu` است. با `--device gpu` برنامه برای تشخیص رنگ، پاک‌سازی اسکن و ترکیب تصویر با زمینهٔ سفید در بازبینی صفحه، از کارت گرافیک کمک می‌گیرد. اگر دستگاه سازگار پیدا نشود یا پردازش شکست بخورد، برنامه دلیل را گزارش می‌کند و به پردازندهٔ مرکزی برمی‌گردد. این گزینه تنظیمات ورد، ابزار تشخیص متن یا مدل ترجمه را تغییر نمی‌دهد.

برای بررسی یک پوشه، پیش‌نمایش چند فایل یا پاک‌سازی همهٔ صفحه‌ها با یک‌بار راه‌اندازی کارت گرافیک، از این فرمان‌ها استفاده کنید.

    revayat-novel clean-scan batch scans --mode survey --json
    revayat-novel clean-scan batch page01.png page02.jpg --mode preview --out previews
    revayat-novel --device gpu clean-scan batch scans --out cleaned --json

برای پاک‌سازی و پیش‌نمایش، پوشهٔ خروجی باید تازه باشد. برنامه فایل‌ها را به ترتیب ورودی و تصویرهای داخل هر پوشه را به ترتیب نام می‌خواند. زیرپوشه‌ها را بررسی نمی‌کند. اگر خواندن صفحه‌ای ممکن نباشد، همان شماره را برای آن نگه می‌دارد و سراغ صفحهٔ بعد می‌رود. در این حالت کد خروج ۱ است. [گزارش هر صفحه](skills/revayat-novel/references/watermarks.md#batch-scanning) را پیش از استفاده از خروجی بررسی کنید.

در نسخهٔ ۳٫۷٫۰ [هشدار Snyk برای naga](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687) همچنان باز است. پایگاه [NIST](https://nvd.nist.gov/vuln/detail/CVE-2024-36761) این مشکل را برای نسخه‌های پیش از ۲۵٫۰٫۰ ثبت کرده است. نسخهٔ هر دو بسته در این پروژه ۳۱٫۰٫۱ است. برنامه فقط شیدر `scan.wgsl` را که همراه آن ساخته شده اجرا می‌کند. صفحه‌های کتاب فقط داده‌های تصویری را در اختیار شیدر می‌گذارند. یک آزمون، هم محتوای شیدر و هم محل فراخوانی آن را بررسی می‌کند. با تنظیم پیش‌فرض، برنامه از این مسیر استفاده نمی‌کند.

برای بازبینی هر صفحهٔ پی‌دی‌اف، پس از ساخت پیش‌نمایش دستور `pages render WORK PAGE` را اجرا کنید. پوشهٔ کار شامل نسخه‌ای از کتاب و تصاویر صفحه‌هاست. آن را خصوصی نگه دارید. [راهنمای بازبینی](docs/editorial.md) قالب گزارش‌ها را توضیح می‌دهد.

<a id="plugin-formats"></a>

## ‏⁧قالب‌های افزونه⁩

- Claude Code: [Plugin](.claude-plugin/plugin.json), [marketplace](.claude-plugin/marketplace.json)
- Codex: [Plugin](.codex-plugin/plugin.json), [marketplace](.agents/plugins/marketplace.json)
- Cursor: [Plugin](.cursor-plugin/plugin.json), [marketplace](.cursor-plugin/marketplace.json)
- Antigravity: [Plugin](.antigravity-plugin/plugin.json)
- Agent Plugins: [Standard manifest](plugin.json)
- [Copilot](.copilot-plugin/plugin.json) · [Devin](.devin-plugin/plugin.json) · [Kimi](.kimi-plugin/plugin.json) · [Gemini CLI](gemini-extension.json) · [Muse](.muse-plugin/plugin.json)
- [Hermes](.hermes-plugin/INSTALL.md) · [OpenCode](.opencode/INSTALL.md) · [Pi](.pi/extensions/INSTALL.md)

‏⁧برای نصب در `Claude Code`، اول بازارچه و بعد خود افزونه را اضافه کنید:⁩

```text
/plugin marketplace add KiaroSama/Revayat-Novel-Skill
/plugin install revayat-novel@revayat-novel-skill
```

‏⁧برای شروع ترجمه از `/revayat-novel:translate-book`، برای ادامه از `/revayat-novel:revayat-novel-resume` و برای بررسی سند از `/revayat-novel:revayat-novel-qa` استفاده کنید. پیش از ترجمه و بازبینی مستقلِ نثر، هر چهار راهنمای `persian`، `persian-writing`، `avoid-ai-writing` و `ux-writing` را بخوانید. نسخهٔ مستقل هم متن کامل هر چهار راهنما را دارد. فهرست کامل راهنماهای فارسی، انگلیسی و روسی در [صفحهٔ راهنماهای بسته](skills/README.md) آمده است.⁩

<a id="vazirmatn-font"></a>

## ‏⁧قلم وزیرمتن⁩

‏⁧چهار وزن معمولی، ضخیم، متوسط و سبکِ [وزیرمتن نسخهٔ `v33.003`](skills/revayat-novel/assets/fonts/vazirmatn/) با [مجوز آزاد قلم](skills/revayat-novel/assets/fonts/vazirmatn/OFL.txt) همراه برنامه‌اند. سازندهٔ سند برای متن فارسی از وزیرمتن استفاده می‌کند و قلم را در فایل ورد می‌گنجاند. برای اینکه بدانید نمایشگر واقعاً از همین قلم استفاده کرده و چیدمان حفظ شده است، خود سند را رندر و بررسی کنید.⁩

<a id="six-stage-workflow"></a>

## ‏⁧روال شش‌مرحله‌ای⁩

‏⁧فایل مبدأ و مسیر خروجی را به عامل بدهید؛ مثلاً «`book.epub` را به فارسی ترجمه کن و فایل ورد قابل ویرایش را در `edition.docx` تحویل بده.» برای هر کتاب پوشهٔ کاری جدا بگذارید. ورودی‌ها، مسئولیت‌ها و شرط پایان هر مرحله در [راهنمای کامل گردش کار](skills/revayat-novel/references/multi-agent-workflow.md) آمده است.⁩

1. ‏⁧**ترجمهٔ اولیه:** نسخهٔ مبدأ را بررسی و وارد کنید. فارسی را روان بنویسید و لحن راوی و طرز حرف‌زدن هر شخصیت را حفظ کنید. املای نام‌ها، عنوان‌ها و اصطلاحات تخصصی را همان موقع در منابع معتبر، مثل وب‌سایت ناشر یا نویسنده، بررسی کنید. نتیجه و نشانی منبع را در واژه‌نامه بنویسید. متن خصوصی کتاب را در جست‌وجوی عمومی وارد نکنید.⁩
2. ‏⁧**حروف‌چینی و صفحه‌آرایی:** برگه‌های تأییدشده را ادغام کنید و سند راست‌به‌چپ بسازید. اندازه‌های مشخص‌شده در مبدأ، بایت‌ها و نسبت ابعاد تصویرها، پاورقی‌های واقعی ورد و فهرست مطالب کلیک‌پذیر را حفظ کنید.⁩
3. ‏⁧**بازبینی مستقل:** درستی معنی و روانی فارسی را جداگانه بسنجید. پیش از اصلاح، همهٔ یافته‌ها را به هماهنگ‌کننده بدهید. اگر بازبین دومی در دسترس نیست، روشن بگویید که همان عامل متن را در نوبتی جدا بررسی کرده است.⁩
4. ‏⁧**اعمال اصلاحات:** پاسخ‌های اصلاح‌شده را ادغام کنید و واژه‌های مصوب و تأکیدهای داخل متن را حفظ کنید. سند را دوباره بسازید و تأییدها را برای نسخهٔ تازه از نو بررسی کنید.⁩
5. ‏⁧**بررسی دوبارهٔ فایل:** بررسی‌های کتاب، ساختار سند و رندر را روی همان نسخه انجام دهید. بعد از دریافت همهٔ نتایج، ایرادها را یک‌جا رفع کنید و بررسی‌های لازم را تکرار کنید.⁩
6. ‏⁧**بازبینی نهایی و تحویل:** فقط نسخه‌ای را تحویل دهید که بررسی همان نسخه تکمیل شده باشد. فایل ورد و گزارش گردش کار را با هم تحویل دهید.⁩

‏⁧کار موازی اختیاری است و به اجازهٔ شما نیاز دارد. دستور `batch plan-shards` یک کتاب را به بخش‌های مستقل تقسیم می‌کند و `batch merge-shards` پاسخ‌ها را دوباره کنار هم می‌گذارد. برای چند کتاب از `batch plan-books` استفاده کنید و برای هر کتاب پوشه و خروجی جدا بگیرید. هر شش مرحله برای تک‌تک کتاب‌ها لازم است. هماهنگ‌کننده واژه‌نامه و گزارش کار را نگه می‌دارد و پاسخ‌ها را ادغام می‌کند.⁩

‏⁧هنگامی که خط فارسی با واژه‌ای انگلیسی آغاز می‌شود، `RLI` (`U+2067`) و `PDI` (`U+2069`) جهت آن خط را از متن اطراف جدا می‌کنند. در متن ساده یا با جهت خودکار، پیش از `RLI` نشانهٔ `RLM` (`U+200F`) را بگذارید. ورد جهت پاراگراف، تراز در ابتدای سطر و قلم خط فارسی را جداگانه تنظیم می‌کند.⁩

### بازبینی گفت‌وگو و گفتار درونی

‏⁧با دستور `revayat-novel speech-review view work` می‌توانید نقل‌قولی را که در چند بند ادامه دارد یک‌جا ببینید و عبارت‌های ایتالیک را بررسی کنید. بازبین مشخص می‌کند هر بخش گفت‌وگو، فکر شخصیت، روایت یا عنوان است. اگر تشخیصش دشوار باشد، می‌تواند آن را نامشخص بگذارد. [راهنمای ثبت و بررسی نظر بازبین](docs/decisions/speech-review.md#decision) توضیح می‌دهد چطور این نظرها را جدا از متن کتاب نگه دارید. پس از ویرایش کتاب، فهرست را دوباره بسازید. تشخیص گفت‌وگوهای بدون نشانه همچنان به خواندن متن نیاز دارد.⁩

### آماده‌سازی نسخهٔ مطالعه

‏⁧شناسهٔ کتاب را از فیلد `revision` در خروجی `revayat-novel qa check work --json` بردارید. پیش‌نویس هم شناسه دارد و تا بازبینی کامل نشده، آمادهٔ تحویل نیست.⁩

- برای اعمال [هفت نقش قلم](docs/decisions/font-profile.md#decision) از `build --font-profile` و فایل `work/font-profile.json` استفاده کنید. در صفحه‌های خروجی، جایگزینی قلم، اتصال حروف و بریدگی متن را بررسی کنید.
- برای [بازبینی نوشته‌های روی تصویر](docs/decisions/illustration-profile.md#decision) از `build --illustration-profile` استفاده کنید. برای هر بار استفاده از تصویر ویرایش‌شده، یک فایل PNG بدون افت کیفیت و یک ماسک لازم است. تصویر اصلی در سند می‌ماند. تغییر حتی یک پیکسل بیرون ماسک باعث رد ویرایش می‌شود.
- برای تحویل نسخهٔ PDF، با دستورهای `edition-pdf prepare`، `record` و `check` تصویر صفحه‌ها و مقصد پیوندها را در کنار سند ورد تأییدشده بررسی کنید. اگر فقط سند ورد را تحویل می‌دهید، تأیید جداگانهٔ PDF لازم نیست.

## ‏⁧نمونه‌دستورها⁩

‏⁧نمونه‌ها با فرض قرارگرفتن `revayat-novel` در `PATH` نوشته شده‌اند. بین استخراج و ساخت سند باید ترجمه و بازبینی را انجام دهید. گزینه‌های هر دستور را با `--help` ببینید.⁩

```text
revayat-novel extract "book.epub" --out "work/book"
revayat-novel web-import "https://example.org/novel/chapter-01" --out "work/web-book"
revayat-novel build "work/book" --out "output/edition.docx"
revayat-novel doc-qa check --help
revayat-novel persian-lint --check --style "excerpt.txt"
revayat-novel eval-score --answers "evaluation-answers.json"
```

‏⁧برای ورود متن ساده، فایل تکی `.txt` یا `.md` را با کدگذاری `UTF-8` بدهید. نشانه‌های مارک‌داون در این مسیر عیناً خوانده می‌شوند. فصل‌های داخل پوشه باید پسوند `.html` یا `.htm` داشته باشند. نام‌هایی مانند `01.html` و `02.html` ترتیب خواندن فصل‌ها را مشخص می‌کنند.⁩

## ‏⁧گزارش‌ها و محدودیت‌ها⁩

‏⁧فایل‌های کار را در فضای خصوصی یا پوشه‌ای جداگانه خارج از مخزن نگه دارید. اگر روایت هنگام ورود کتاب پوشهٔ کاری تازه‌ای داخل مخزن بسازد، فایل چشم‌پوشی گیت را هم در همان پوشه می‌گذارد. پیش از افزودن فایل‌ها به گیت، پوشه‌های کاری قبلی و مسیرهای جداگانهٔ گزارش و رندر را بررسی کنید. فایل‌های مبدأ و بازبینی را بیرون از تاریخچهٔ مخزن نگه دارید.⁩

‏⁧هماهنگ‌کننده کنار فایل ورد گزارش `translation_YYYY-MM-DD_HH-mm-ss_UTC.log` را با کدگذاری `UTF-8` می‌نویسد. وضعیت ورودی، اصلاحات، دلیل توقف، نتیجهٔ بررسی‌ها و شناسهٔ نسخهٔ تحویلی را در آن ثبت کنید. برای ثبت گزارش هر دستور، گزینهٔ `--log-dir <work>` را بدهید تا برنامه گزارش را در `<work>/logs/` بنویسد. گزارش و پوشهٔ کاری را برای ادامهٔ کار نگه دارید و پیش از اشتراک‌گذاری، اطلاعات خصوصی را از گزارش حذف کنید. [راهنمای نگهداری و گزارش کار](skills/revayat-novel/references/preservation-and-logging.md) جزئیات را توضیح می‌دهد.⁩

‏⁧برای بازشناسی طولانی یا کتابی با بیش از حدود ۲۰۰٬۰۰۰ نویسه در متن مبدأ، اول اجازه بگیرید. بررسی پوشش متنِ اسکن، دقت بازشناسی را ثابت نمی‌کند. کتاب‌هایی که متنشان با اندازهٔ صفحه جابه‌جا می‌شود شاید اصلاً ابعاد ثابتی نداشته باشند. اگر بخشی از مبدأ استخراج نشده یا معلوم نیست بازبینی و رندر چه بخش‌هایی را پوشش داده‌اند، تحویل را متوقف کنید.⁩

‏⁧[نمونه‌های ارزیابی](evaluation/cases.json) و [آزمون آفلاین محیط ایزوله](tests/sandbox/README.md) تعداد مشخصی از حالت‌ها را بررسی می‌کنند. نتیجهٔ آن‌ها گواه کیفیت ادبی کتاب یا ممیزی کامل امنیتی نیست.⁩

<a id="architecture"></a>

## ‏⁧معماری⁩

‏⁧خط فرمان و فضای کاری با `Rust` نوشته شده‌اند. `book.json` مرجع اصلی وضعیت کتاب است. پاسخ‌های تأییدشده پس از اعتبارسنجی و زیر قفل اعمال می‌شوند تا اطلاعات لازم برای بازیابی از بین نرود. سازندهٔ ورد کتاب و دارایی‌هایش را می‌خواند. ابزارهای بررسی، ساختار سند را می‌سنجند و مدرک بازبینی را به نسخهٔ مشخصی از کتاب پیوند می‌دهند.⁩

<a id="repository-layout"></a>

## ‏⁧چیدمان مخزن⁩

‏⁧`crates/` شامل خط فرمان، مدل کتاب، ابزارهای ورود، پردازش فارسی، ساخت ورد، مراحل ترجمه، نصب و ارزیابی است.⁩

‏⁧`bin/` محل فایل نهایی `revayat-novel.exe` در ویندوز و `revayat-novel` در لینوکس است. [پوشهٔ اسکیل‌ها](skills/README.md) راهنمای کتاب، اسکیل‌های ویرایش و قلم‌ها را دارد. نمونه‌های ارزیابی در [`evaluation/`](evaluation/) و تعریف آزمون‌های خودکار در [`.github/workflows/`](.github/workflows/) هستند.⁩

‏⁧شیوهٔ تقسیم و هماهنگی کار از [deusyu/translate-book](https://github.com/deusyu/translate-book) الهام گرفته است. ایدهٔ حفظ چیدمان با مدل میانی کتاب از [BabelDOC](https://github.com/funstory-ai/BabelDOC) می‌آید.⁩

<a id="releases-and-tags"></a>

## ‏⁧انتشارها و تگ‌ها⁩

‏⁧پس از پوش، روی همان شاخه دو گردش کار [آزمون‌های اصلی](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml) و [بررسی محیط ایزوله](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/sandbox-validation.yml) را اجرا کنید. پیش از انتشار از شاخهٔ `main`، مطمئن شوید هر دو آزمون و اسکن خودکار `Gitleaks` برای همان کامیت موفق بوده‌اند.⁩

‏⁧نشان `Version` بر اساس [تگ‌های گیت](https://github.com/KiaroSama/Revayat-Novel-Skill/tags) به‌روز می‌شود. بسته‌ها را از [صفحهٔ انتشارهای گیت‌هاب](https://github.com/KiaroSama/Revayat-Novel-Skill/releases) بگیرید.⁩

‏⁧گردش کار انتشار، فایل‌های اجرایی را در محیط محافظت‌شدهٔ `revayat-novel-signing` در `GitHub Actions` امضا می‌کند. هنگام انتشار، اگر تگ نسخه هنوز وجود نداشته باشد، گردش کار آن را روی کامیتی می‌سازد که فایل‌های اجرایی از آن ساخته شده‌اند. تگ موجود باید به همان کامیت با همان `SHA` اشاره کند.⁩

‏⁧[راهنمای بررسی امضا](docs/signing/README.md) توضیح می‌دهد چطور امضای `Authenticode` در ویندوز، امضای `Ed25519` در لینوکس، هش‌های `SHA256SUMS.txt` و گواهی گیت‌هاب دربارهٔ منشأ ساخت را بررسی کنید.⁩

‏⁧نتایج روی ویندوز `x64` ثبت شده‌اند. زمان و مصرف رم، میانهٔ پنج بار اجرای هر دستور است.⁩

| ‏⁧دستور⁩ | ‏⁧`v2.0.0` (پایتون)⁩ | ‏⁧`v3.0.0` (فقط `Rust`)⁩ | ‏⁧تغییر⁩ |
| --- | --- | --- | --- |
| `doctor --json` | ‏⁧۲۱۹۴٫۱ میلی‌ثانیه / ۱۳۷٫۰ مگابایت رم⁩ | ‏⁧۴۲٫۳ میلی‌ثانیه / ۶٫۳ مگابایت رم⁩ | ‏⁧۹۸٫۱٪ سریع‌تر، ۹۵٫۴٪ رم کمتر⁩ |
| ‏⁧`persian-lint` (۵۰۰ خط)⁩ | ‏⁧۱۶۰٫۹ میلی‌ثانیه / ۱۸٫۱ مگابایت رم⁩ | ‏⁧۵۹٫۲ میلی‌ثانیه / ۷٫۶ مگابایت رم⁩ | ‏⁧۶۳٫۲٪ سریع‌تر، ۵۷٫۹٪ رم کمتر⁩ |
| ‏⁧`chunk build` (کتاب نمونه)⁩ | ‏⁧۲۵۵٫۰ میلی‌ثانیه / ۲۴٫۱ مگابایت رم⁩ | ‏⁧۴۱٫۱ میلی‌ثانیه / ۷٫۵ مگابایت رم⁩ | ‏⁧۸۳٫۹٪ سریع‌تر، ۶۸٫۸٪ رم کمتر⁩ |
| ‏⁧`persian-lookup` (۲۰۰ خط)⁩ | ‏⁧۱۴۲٫۵ میلی‌ثانیه / ۱۴٫۷ مگابایت رم⁩ | ‏⁧۱۸۴٫۷ میلی‌ثانیه / ۸٫۱ مگابایت رم⁩ | ‏⁧۲۹٫۷٪ کندتر، ۴۵٫۳٪ رم کمتر⁩ |
| ‏⁧حجم برنامه⁩ | ‏⁧۲۳۸ اسکریپت پایتون و شل (۲٫۵ مگابایت)، به‌اضافهٔ مفسر و محیط مجازی پایتون⁩ | ‏⁧۱ فایل اجرایی بومی (۲۲٫۴ مگابایت)، بدون وابستگی به پایتون⁩ | |

## ‏⁧نویسنده⁩

[Kiaro Sama](https://github.com/KiaroSama) · [Kiaro.Sama.Dev@gmail.com](mailto:Kiaro.Sama.Dev@gmail.com)

## ‏⁧مجوز⁩

‏⁧حق نشر روایت متعلق به `Kiaro Sama` است. این پروژه با مجوز [GPL-3.0-or-later](LICENSE) منتشر می‌شود.⁩

<a id="donate"></a>

## ‏⁧حمایت مالی⁩

‏⁧اگر این پروژه به کارتان آمد، حمایت شما مایهٔ قدردانی است.⁩

</div>

| Currency | Network | Address |
| --- | --- | --- |
| Bitcoin (BTC) | Bitcoin | `bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt` |
| USDT, BNB, USDC, etc. | BEP20 | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
| USDT, TRX, USDC, etc. | TRC20 | `TWBA3xFTqgZAeAYMxqo85xWnzvty3DcAhw` |
| Ethereum (ETH) | ERC20 | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
| TON | TON | `UQCN8Umo_OfOWqImZetQsrNStPcmLkMAKajFyiCOhso23NDb` |
| Litecoin (LTC) | LTC | `ltc1qntqnnrunadurnw4cshv3qgspywrueyyeyngwuy` |
| Solana (SOL) | Solana | `7B2wkczUjmkDhETwQuknBL8sUsbuV7nErxc317TmQuwR` |
| Polygon (POL) | Polygon | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
