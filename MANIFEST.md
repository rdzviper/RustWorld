# MANIFEST.md — Манифест форка Folomkin Life (`rdzviper/RustWorld`)

Этот документ описывает архитектуру, правила ведения и стратегию синхронизации нашего форка **Folomkin Life** с исходным репозиторием **`Folombas/RustWorld`**.

> Исходная память и отчёты upstream-проекта находятся в `AI_CONTEXT.md` и `docs/`. Этот манифест хранится в отдельном файле намеренно, чтобы не создавать merge-конфликтов при подтягивании обновлений из `upstream`.

---

## 1. Назначение и инфраструктура

- **Продукт:** **Folomkin Life** — браузерная 3D-версия города на базе Rust + Bevy (WASM + WebGPU).
- **Upstream (исходный проект):** `https://github.com/Folombas/RustWorld` (remote `upstream`, ветка `main`).
- **Наш форк (origin):** `https://github.com/rdzviper/RustWorld` (remote `origin`, ветка `main`).
- **Продакшен (GitHub Pages):** `https://rdzviper.github.io/RustWorld/`
- **Автодеплой:** `.github/workflows/pages.yml` — запускается автоматически при пуше в `main` (кроме doc-only изменений) и вручную через *workflow_dispatch*.

---

## 2. Главный принцип: постоянная портируемость из `upstream`

Мы развиваем **Folomkin Life** поверх активного исходного репозитория `Folombas/RustWorld` и **обязаны сохранять возможность легко переносить к себе все новые наработки из `upstream`** (новых персонажей/животных, звуки, `surface_height(x, z)`, коллизии, рефакторинг, оптимизации FPS и т.д.).

### Обязательные правила минимального диффа

1. **Не переименовывать внутренности проекта.**
   Имя крейта (`rustworld` в `Cargo.toml`), структура модулей `src/*`, имена систем/ресурсов/файлов и CLI-флаги остаются как в `upstream`. Брендинг **Folomkin Life** живёт строго на уровне пользовательского UI (`WINDOW_TITLE` в `src/config.rs`, карточка в `src/menu.rs`, `web/index.html`).
2. **Изолировать форк-специфичные файлы.**
   Всё, что относится только к вебу или нашему продукту, хранить в отдельных файлах/модулях, которых нет в `upstream`:
   - `MANIFEST.md`, `AGENTS.md`
   - `web/index.html`
   - `scripts/prepare_web_assets.py`
   - `.github/workflows/pages.yml`
   - `assets/fonts/TitanOne-Regular.ttf`
   - Новые продуктовые фичи исключительно для *Folomkin Life* выносить в отдельный модуль/плагин (например, `src/folomkin/`), подключая его 1–2 строками в `src/main.rs`.
3. **Не редактировать `AI_CONTEXT.md`, `README.md` и `docs/*` из `upstream`.**
   В исходном репозитории эти файлы меняются почти в каждой сессии. Вся документация и заметки нашего форка ведутся в `MANIFEST.md`.
4. **Не делать крупных рефакторингов upstream-файлов в форке.**
   Крупные изменения структуры (разбиение `layout.rs`, `building.rs`, `props.rs`, `industry.rs`, введение `surface_height(x, z)`, коллизии) сначала фиксируются в upstream-issues и по возможности забираются оттуда:
   - `Folombas/RustWorld#1` — разбиение 4 монолитных файлов
   - `Folombas/RustWorld#2` — единая функция `surface_height(x, z)`
   - `Folombas/RustWorld#3` — коллизии героя и камеры
5. **WASM-код в upstream-файлах — только через `#[cfg(target_arch = "wasm32")]`.**
   Нативная ветка (`#[cfg(not(target_arch = "wasm32"))]`) должна оставаться максимально близкой к исходному коду `upstream`, чтобы merge-конфликты были тривиальными и локальными.
6. **Уступать upstream-реализации при совпадении фиксов.**
   Если `upstream` реализует `surface_height(x, z)` или чинит Z-fighting/высоты объектов у себя, при слиянии заменяем наши временные патчи в `infrastructure.rs`, `river.rs`, `props.rs`, `layout.rs`, `vehicles.rs` на upstream-код, сокращая наш дифф.

---

## 3. Процедура переноса наработок из `upstream`

```bash
git fetch upstream
git checkout main
git merge upstream/main   # или git cherry-pick <commit> для выборочного переноса
```

### Обязательный чек-лист после каждого merge / cherry-pick из `upstream`

Перед пушем в `origin/main` проверить 6 пунктов:

1. **Нет прямого чтения ФС в WASM:**
   Поиск новых `std::fs::`, `File::`, `image::open`, `assets_dir()` в изменённых файлах.
   - Мелкие файлы (`< 1 МБ`, таблицы, бинарные сетки, палитры) — под `#[cfg(target_arch = "wasm32")]` через `include_bytes!` / `include_str!`.
   - Тяжёлые ассеты (текстуры, `.glb`, аудио) — через `AssetServer` (`load_cpu_image` для CPU-обработки текстур или обычный `asset_server.load`).
2. **Нет несовместимых std-вызовов в WASM:**
   Проверить отсутствие `std::thread::spawn`/`scope`, `std::time::Instant::now()` (заменять на `crate::util::Instant`), `std::env::args()`, `std::process::exit()` в коде, компилируемом под `wasm32`.
3. **Обновлён `scripts/prepare_web_assets.py`:**
   - Папки `assets/fonts/`, `assets/models/`, `assets/shaders/`, `assets/textures/trees/cards/` копируются в `dist/assets/` целиком.
   - Если в `upstream` появились новые категории ассетов (например, `assets/audio/`) или новые текстуры в `assets/textures/`, их нужно явно добавить в `COPY_DIRS` или `RESIZE_JPGS` в `scripts/prepare_web_assets.py` (и следить за бюджетом веса `dist/assets/`, цель — до ~15–20 МБ).
4. **`Cargo.toml` совместим с `wasm32-unknown-unknown`:**
   - `dynamic_linking` остаётся строго в `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`.
   - `webgpu`, `getrandom` (`wasm_js`), `web-time` сохранены в `[target.'cfg(target_arch = "wasm32")'.dependencies]`.
   - Новые крейты/фичи (аудио, физика и т.д.) не ломают сборку `wasm32-unknown-unknown`.
5. **Сохранён веб-фронтенд и брендинг Folomkin Life:**
   - `src/config.rs`: `WINDOW_TITLE = "Folomkin Life"`
   - `src/menu.rs`: логотип `Folomkin Life` (`TitanOne-Regular.ttf`, белые буквы на голубом фоне, без упоминаний Rust/Bevy)
   - `src/main.rs`: `AssetMetaCheck::Never`, `canvas: Some("#bevy")`, `fit_canvas_to_parent: true`, `prevent_default_event_handling: true`
   - `web/index.html`: заголовок и экран загрузки `Folomkin Life`
6. **Проверка сборки и живого сайта:**
   После `git push origin main` дождаться зелёного статуса GitHub Actions (`Deploy RustWorld to GitHub Pages`) и проверить https://rdzviper.github.io/RustWorld/ в браузере с WebGPU.

---

## 4. Текущая карта отличий форка от `upstream/main`

### Новые файлы (только в нашем форке — без риска конфликтов)
- `MANIFEST.md`, `AGENTS.md` — правила форка и инструкции агентам
- `GAME_DESIGN.md` — геймдизайн курьерского режима **Folomkin Life** (заказы, «Пятёрочка», сытость, рейтинг Достависты)
- `.github/workflows/pages.yml` — сборка WASM (`web-release` + `wasm-bindgen` + `wasm-opt -Os`) и деплой на GitHub Pages
- `web/index.html` — полноэкранный контейнер `#bevy`, проверка WebGPU, экран загрузки `Folomkin Life`
- `scripts/prepare_web_assets.py` — подготовка и сжатие ассетов для веба (`~104 МБ → ~9 МБ`)
- `assets/fonts/TitanOne-Regular.ttf` — мультяшный шрифт логотипа (OFL)

### Изменённые файлы `upstream`
- **WASM / WebGPU-адаптация (постоянный слой форка):**
  - `Cargo.toml` — разделение `dynamic_linking` (native) и `webgpu`/`getrandom`/`web-time` (wasm32), профиль `web-release`
  - `src/util/mod.rs` — кросс-платформенный `Instant`
  - `src/main.rs` — `AssetMetaCheck::Never` и параметры окна для `#bevy`
  - `src/dev.rs` — заглушка `parse_args()` под `wasm32`
  - `src/city/mod.rs`, `src/city/materials.rs` — асинхронная загрузка текстур асфальта под `wasm32`
  - `src/island/mod.rs`, `src/island/terrain.rs`, `src/island/terrain_material.rs` — `include_bytes!` для карт высот/воды и асинхронная сборка `D2Array` текстур террейна под `wasm32`
  - `src/island/water.rs` — `include_str!` для `springs.txt`, `WARMUP_STEPS = 800` под `wasm32`
  - `src/island/environment.rs` — асинхронная загрузка текстур деревьев/карточек листвы без `std::thread::scope` под `wasm32`
  - `src/island/vehicles.rs` — `include_bytes!` для палитр машин под `wasm32`
- **Брендинг `Folomkin Life` (постоянный слой форка):**
  - `src/config.rs` (`WINDOW_TITLE`)
  - `src/menu.rs` (карточка главного меню и логотип)
- **Временные патчи геометрии и высот (можно заменить на upstream после закрытия `Folombas/RustWorld#2`):**
  - `src/world/infrastructure.rs` — неперекрывающиеся рамки `add_frame` для площадей, мостов и брусчатки (убран Z-fighting)
  - `src/world/river.rs` — смещение теневой кромки набережной от Z-fighting
  - `src/plan/layout.rs` — вынос фонарей моста с парапета на тротуар моста
  - `src/city/props.rs` — высоты фонарей, скамеек (`bench_ground_y`), приземление фонтанов/ротонд/изгородей/клумб
  - `src/island/vehicles.rs` — `y = 0.02` для припаркованных машин
