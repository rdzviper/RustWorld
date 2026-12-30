# Plan 003: Редкая миссия «Тимлид: отжим денег и домой до темноты» + рефакторинг пула редких миссий

**Статус:** Implemented (deploying)  
**Дата:** 2026-12-30  
**Глубина планирования:** Moderate (подготовительный рефакторинг + новая игровая миссия + 1 fresh-eyes проход)  
**Изоляция форка:** Строго внутри `src/folomkin/` согласно `MANIFEST.md` (ноль изменений в upstream-файлах).

---

## 1. Контекст и требования (из интервью + `folomkin.wiki`)

### Зафиксированные решения интервью
1. **Структура миссии:** Сразу при старте миссии открывается диалог с тимлидом (отжим денег + ультиматум вернуться домой до темноты), после успешного диалога — спринт домой до наступления темноты.
2. **Дом и «до темноты»:** Дом — конкретная панелька (`BuildingStyle::PanelBlock`) в спальном районе с 3D-маяком и вывеской «ДОМ». При переходе к спринту игровые часы `DayCycle` переводятся на ранний вечер (`19:30`), и нужно добежать до наступления темноты (`21:30`) за `70` секунд реального времени.
3. **Экономика (высокие ставки):**
   - Отбился в диалоге **и** успел домой до темноты → **победа**: `+1500 ₽` и `+250` рейтинга Достависты (как в «ТЦ Дубровка»), смена завершается и идёт в глобальный рейтинг.
   - Провал (сдался/сорвался в диалоге, не успел до темноты или кончилась сытость по пути) → **заработок этой смены сгорает в `0 ₽`** (корректно откатываются начисленные за смену рубли из `profile.total_earned` без ухода в минус), смена всё равно засчитывается в глобальный рейтинг (`shifts_completed += 1`).
4. **Лор (`folomkin.wiki/terms/timlid.html`):** Собирательный образ тимлида из ближнего круга — проверяет отчёты, «называет бездельником», забирает долю дохода («25% дохода, ещё 25% — вкусняшки из Пятёрочки»), требует «аппрув тимлида» на покупки (ботинки, джинсы с начёсом с Садовода), грозит «перекрыть поток хрючева» и «домашнюю пиццу / пельмени», а побег от него — «под айти-пальму». Без 3D-модели NPC и озвучки.
5. **Архитектура:** Подготовительный рефакторинг («Make the change easy, then make the change») — вынести общий диспетчер пула редких миссий (`src/folomkin/rare_missions.rs`) и переиспользуемые HUD-модалки диалога/итогов, чтобы будущие 3-я, 4-я миссии добавлялись за 1 файл.

### Границы (Out of Scope)
- Новые 3D-модели NPC / GLB-ассеты / озвучка.
- Правки upstream-файлов (`src/env/lighting.rs`, `src/plan/layout.rs`, `src/ui.rs` и т.д. не трогаем — `DayCycle` уже `pub` ресурс!).
- Добавление native `cargo test` в GitHub Actions (CI остаётся WASM-only).

---

## 2. Подготовительный рефакторинг («Make the change easy, then make the change»)

Сейчас `DubrovkaMission` жёстко вшит в `mod.rs`, `orders.rs`, `mobile.rs` и `hud.rs` (отдельные `ActiveModal::DubrovkaDialog` / `DubrovkaEnding`, хардкод текстов баннера и шкал диалога). Добавление 2-й миссии влоб раздуло бы `hud.rs` и усложнило добавление 3-й/4-й миссий.

### Что выносим в `src/folomkin/rare_missions.rs`
1. **Единый enum и пул:**
   ```rust
   pub const RARE_MISSION_THRESHOLD: i32 = 400;

   #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
   pub enum RareMissionKind {
       #[default]
       Dubrovka,
       Teamlead,
   }

   pub const RARE_MISSION_POOL: &[RareMissionKind] = &[
       RareMissionKind::Dubrovka,
       RareMissionKind::Teamlead,
   ];
   ```
2. **Единый ресурс-диспетчер `RareMissionHub`:**
   - `pub offered: Option<RareMissionKind>` — какая случайная миссия сейчас выпала (показывает баннер `[M]` в HUD).
   - `pub active: Option<RareMissionKind>` — какая миссия сейчас выполняется (ставит на паузу обычные заказы).
   - Анти-повтор при выборе: учитывает `profile.last_rare_mission` (необязательное 7-е поле в `storage.rs`), выбирая случайно среди миссий `!= last_rare_mission`, когда в пуле `> 1` миссии.
   - Тестовый оверрайд из `localStorage` (`folomkin_life_force_rare_v1 = "teamlead" | "dubrovka"`) для детерминированной проверки в браузере.
3. **Общие view-структуры для `hud.rs`:**
   - `RareBannerView { title, subtitle }`
   - `RareNavView { text, color }`
   - `RareDialogView { speaker, body, reaction, left_label, left_value, right_label, right_value, choices: Vec<String> }`
   - `RareEndingView { title, title_color, body, credits }`
   - В `ActiveModal`: заменяем `DubrovkaDialog` / `DubrovkaEnding` на `RareDialog` / `RareEnding` (и `PanelKind::RareBanner`, `PanelKind::RareDialogModal`, `PanelKind::RareEndingModal`).
   - `hud.rs` перестаёт знать детали конкретных миссий: просто спрашивает текущую вьюху у диспетчера (или `dubrovka` / `teamlead` через helper-функцию) и пересылает клики выбора (`choose_dialog(idx)`), старта (`[M]` / баннер) и рестарта!

---

## 3. Дизайн миссии «Тимлид: отжим денег и домой до темноты» (`src/folomkin/teamlead.rs`)

### 3.1. Машина состояний (`TeamleadPhase`)
```text
Idle ──(старт с [M] / баннера)──▶ Dialog(0..=2)
                                      │
          ┌───────────────────────────┴───────────────────────────┐
          ▼ (сдался / pressure >= 100 / после узла 2 провал)      ▼ (отбился: pressure < 65 && conviction >= 55)
  Ending(Failure(GaveIn | Furious | Extorted))               RunHome (DayCycle 19:30 → 21:30 за 70с)
                                                                  │
                                          ┌───────────────────────┼───────────────────────┐
                                          ▼ (успел к ДОМУ)        ▼ (время вышло)         ▼ (сытость 0%)
                                    Ending(Victory)      Ending(Failure(CurfewMissed))  Ending(Failure(Starved))
```

### 3.2. Диалог с тимлидом (3 узла, 2 шкалы)
- **Левая шкала:** `Убедительность` (`conviction`, старт `50%`, победный порог `>= 55%`).
- **Правая шкала:** `Напор тимлида` (`pressure`, старт `55%`, мгновенный срыв при `>= 100%`, победный порог `< 65%`).
- **Узел 0 — Входящий звонок (Отчёт и побор 25%):**
  - *Тимлид (громкая связь):* «Алло, бездельник! Где отчёт за смену? Считаем: 25% дохода сдаёшь мне, ещё 25% ты и так спустил на вкусняшки из Пятёрочки. Переводи выручку — и чтобы до темноты был дома!»
  - Варианты:
    1. *Спокойный отчёт:* «Всё по делу: заказики закрыты, норма выполнена — выручка нужна на проезд по „Тройке“ и смену.» (`pressure -15`, `conviction +15`)
    2. *Съехать на юмор:* «Какие 25%? В Достависте сегодня одни мелкие заказы, на булочку едва хватает…» (`pressure +10`, `conviction -5`)
    3. *Дерзко:* «Я сам себе тимлид! Скоро в айти ворвусь и улечу под айти-пальму!» (`pressure +30`, `conviction -20`)
    4. *Сдаться:* «Ладно, забирай весь заработок за смену, только не ругайся…» (мгновенно `Failure::GaveIn`)
- **Узел 1 — Аппрув покупок и контроль:**
  - *Тимлид (проверка чеков):* «А кто тебе дал аппрув на кружку цикория и новые ботинки?! Без моего одобрения даже шнурки не покупаются! Или отдаёшь деньги смены, или перекрываю поток хрючева и домашнюю пиццу!»
  - Варианты:
    1. *Дипломатично:* «Аппрув ценю! Цикорий взял чисто ради бодрости — зато принесу больше денег с дальняков.» (`pressure -15`, `conviction +15`)
    2. *Пообещать исправиться:* «Больше без аппрува ни одной булочки! Можно оставить заработок смены себе?» (`pressure -5`, `conviction +5`, при `conviction < 55` → `pressure +15`)
    3. *Вспылить:* «На рынке Садовод сами джинсы с подворотами выбирали — а мне за цикорий отчитываться?!» (`pressure +35`, `conviction -20`)
    4. *Сдаться:* «Хорошо, отдаю всю смену, лишь бы не перекрывали пельмени…» (`Failure::GaveIn`)
- **Узел 2 — Ультиматум «до темноты»:**
  - *Тимлид (финальное условие):* «Ладно, допустим, отчёт я принял. Деньги пока оставь при себе — но солнце уже садится! Чтобы до темноты был в родной панельке в спальном районе, иначе вся смена сгорит в ноль!»
  - Варианты:
    1. *Принять вызов:* «Принято, шеф! Выдвигаюсь в спальный район — успею до заката!» (`pressure -15`, `conviction +10`)
    2. *Выторговать премию:* «А если успею засветло — похвалишь и накинешь премию за рекорд?» (`pressure -5` при `conviction >= 65`, иначе `+20`, `conviction +5`)
    3. *Нахамить:* «Не успею — переночую в парке, я взрослый курьер!» (`pressure +40`, `conviction -25`)

### 3.3. Спринт домой до темноты (`RunHome`)
- **Выбор здания «ДОМ»:** В `spawn_teamlead_world` выбираем из `CityPlan` конкретный `BuildingStyle::PanelBlock` в центральном ряду спального района (фасад `Facing::North` у проезда `z ≈ 170`, ближайший по `x` к `0.0`).
  - Точка входа: `front_local = b.pos + dir * (dir.x.abs() * half.x + dir.y.abs() * half.y + 3.5)` → переводим в мировые координаты (`CITY_X + x * CITY_SCALE`, `CITY_Z + z * CITY_SCALE`) — гарантированно на тротуаре вне коллайдера здания.
  - 3D-визуал (виден только в `RunHome`): высокий тёплый янтарно-золотой луч маяка (`Cylinder(0.75, 68.0)`), входное кольцо у подъезда (`Cylinder(2.8, 0.14)`) и светящаяся вывеска **«ДОМ»** над крышей выбранной панельки.
- **Управление небом и таймером (`DayCycle`):**
  - При входе в `RunHome`: сохраняем `saved_cycle: Option<(f32, bool)>` (`day_cycle.speed`, `day_cycle.paused`), ставим `curfew_left = 70.0`, `day_cycle.paused = true`, `day_cycle.hour = 19.5`.
  - Каждый кадр `RunHome` (если не открыт магазин/модалка — хотя при `RunHome` магазин можно оставить доступным, если вдруг нужен цикорий/еда! Пока магазин открыт, таймер комендантского часа на паузе, как и голод):
    - `curfew_left = (curfew_left - dt).max(0.0)`
    - `progress = 1.0 - curfew_left / 70.0`
    - `day_cycle.hour = 19.5 + 2.0 * progress` (`19:30 → 21:30`, плавный закат и включение фонарей).
  - При завершении миссии или `restart_shift`: восстанавливаем `day_cycle.speed` и `day_cycle.paused` из `saved_cycle`.
- **Условие прибытия домой:**
  - Подбежал на `<= 4.0 м` (автозачёт) или `<= 5.5 м` + `[E]` / мобильная кнопка «Войти домой» → `Ending(Victory)`!
  - `curfew_left <= 0.0` → `Ending(Failure(CurfewMissed))`!
  - `shift.satiety <= 0.0` во время `RunHome` → `Ending(Failure(Starved))`!

### 3.4. Экономика и запись в глобальный рейтинг
- **При старте миссии:** `profile.rare_mission_progress = 0`, `profile.last_rare_mission = Some(RareMissionKind::Teamlead)`, `save_profile(profile)`.
- **При `Victory`:**
  - `shift.money += 1500; shift.shift_earned += 1500; shift.shift_rating += 250; shift.shift_delivered += 1;`
  - `profile.total_earned += 1500; profile.total_rating += 250; profile.total_delivered += 1;`
  - `profile.record_shift(...)` → `save_profile` → `sync_leaderboard`.
- **При `Failure(_)` (сгорание заработка смены в ноль):**
  - `let burned = shift.shift_earned;`
  - `profile.total_earned = (profile.total_earned - burned).max(0);`
  - `shift.shift_earned = 0; shift.money = 0;`
  - `profile.record_shift(shift.shift_rating, shift.shift_delivered, 0)` → `save_profile` → `sync_leaderboard`.
  - **Почему не конфликтует с античитом сервера:** `orders.rs` не шлёт запросы на сервер при каждом заказе — отправка идёт только в конце смены. Значит на сервере до сих пор лежит до-сменный `total_earned`, а после вычитания `burned` клиент отправляет `new_total_earned == old_total_earned` и `shifts + 1` — монотонность сервера полностью соблюдена.

---

## 4. Success Criteria

1. В `RARE_MISSION_POOL` участвуют 2 миссии: `Dubrovka` и `Teamlead`; каждые 400 очков рейтинга случайно выбирается одна из них (с защитой от повтора подряд).
2. При старте миссии «Тимлид» сразу открывается 3-узловой диалог с 2 шкалами (`Убедительность` / `Напор тимлида`), работающий и с клавиатуры (`1–4`), и касанием на телефоне.
3. При успехе диалога `DayCycle` переводится на закат (`19:30 → 21:30` за `70` сек), появляется 3D-маяк и вывеска «ДОМ» в спальном районе, навигатор показывает стрелку, дистанцию и обратный отсчёт до темноты.
4. Победа (добежал до дома засветло) начисляет `+1500 ₽` и `+250` рейтинга; любой провал сжигает заработок текущей смены в `0 ₽` (с корректным откатом из `profile.total_earned`) и записывает смену в глобальный рейтинг; счётчик `rare_mission_progress` остаётся `0`.
5. После завершения миссии параметры `DayCycle` (`speed`, `paused`) восстанавливаются.
6. Есть рабочий console-шорткат для мгновенного запуска именно миссии с тимлидом в браузере.
7. Зелёный билд и деплой WASM в GitHub Actions без ошибок/предупреждений компиляции.

---

## 5. Risk Assessment

| Риск | Влияние | Митигация |
| --- | --- | --- |
| `profile.total_earned` рассинхронится при сгорании заработка смены | Неправильные деньги в глобальном рейтинге или уход в минус | Вычитать строго `shift.shift_earned` с `.max(0)` и покрыть unit-тестом сценарий «заработал 1200 ₽ за 2 заказа → провалил Тимлида → `total_earned` вернулся к исходному» |
| Конфликт Bevy-запросов (`B0001` panic) при добавлении маяков «ДОМ» или рефакторинге `hud.rs` | Падение игры в рантайме | Взаимно исключающие `Without<...>` фильтры на всех запросах к `&mut Visibility` / `&mut Node` / `&mut Text`; системы `dubrovka` и `teamlead` работают строго со своими маркер-компонентами |
| «Зависший» `DayCycle.paused = true` после выхода в меню или рестарта смены | Часы в городе перестают идти | Хранить `saved_cycle` в `TeamleadMission` и гарантированно восстанавливать в `finish()` И в `reset()` (вызываемом из `restart_shift`) |
| Игрок находится в промзоне (самая дальняя точка) и не успевает добежать до дома | Нечестный провал | Выбирать `PanelBlock` в северном ряду спального района (`z ≈ 159..181`, близко к центру и мостам): от любой точки карты ≤ 280 м, на спринте 8.5 м/с ~35 с при лимите 70 с |
| Поломка существующей миссии «ТЦ Дубровка» при рефакторинге | Регрессия фичи | Сохранить все 3 существующих unit-теста Дубровки и обновить их под новый `RareMissionHub` |

---

## 6. Affected Files / Areas

- **Новый:** `src/folomkin/rare_missions.rs` — пул редких миссий, `RareMissionHub`, анти-повтор, `localStorage`-оверрайд, общие view-типы (`RareBannerView`, `RareDialogView`, `RareEndingView`, `RareNavView`).
- **Новый:** `src/folomkin/teamlead.rs` — 3-узловой диалог с тимлидом (лор `folomkin.wiki`), выбор `PanelBlock` «ДОМ», 3D-маяк и вывеска, закатный таймер `70` сек (`DayCycle` `19:30 → 21:30`), сгорание заработка смены при провале, unit-тесты.
- **Изменяемые (все в `src/folomkin/`):**
  - `src/folomkin/mod.rs` — подключить `rare_missions` и `teamlead`, переименовать `ActiveModal::{RareDialog, RareEnding}`, обновить `tick_hunger_and_buffs` и `restart_shift` (передать `ResMut<DayCycle>`).
  - `src/folomkin/storage.rs` — добавить `last_rare_mission: Option<u8>` (обратно совместимо с 4- и 6-польным форматом) + `consume_forced_rare_mission()` для `folomkin_life_force_rare_v1`.
  - `src/folomkin/dubrovka.rs` — убрать дублируемую логику анлока/пула в `RareMissionHub`, добавить методы для выдачи `RareDialogView` / `RareEndingView` / `RareNavView`.
  - `src/folomkin/orders.rs`, `src/folomkin/mobile.rs` — проверять `rare.is_active()` и `near_special_interact` вместо прямых полей `DubrovkaMission`.
  - `src/folomkin/hud.rs` — переключить баннер, диалоговую модалку, экран итогов и навигатор на общие view-структуры из `rare_missions.rs` (динамические подписи шкал и цвета рамок).

---

## 7. Test Strategy

### Unit-тесты (в `teamlead.rs`, `rare_missions.rs`, `dubrovka.rs`, `storage.rs`)
1. **Диалог тимлида — победа:** вежливо-дипломатичный путь через 3 узла переводит фазу из `Dialog(0)` в `RunHome`, сбрасывает `rare_mission_progress` в `0`.
2. **Диалог тимлида — провал:**
   - Сдача (`GaveIn`) сразу завершает смену и сжигает `shift_earned` (и откатывает его из `profile.total_earned` без ухода в минус).
   - Дерзкие ответы доводят `pressure >= 100` → `Failure(TeamleadFurious)` + сгорание заработка смены.
3. **Закат и таймер:** тик `curfew_left` до `0.0` переводит в `Failure(CurfewMissed)`, сжигает заработок смены, инкрементирует `shifts_completed`.
4. **Прибытие домой вовремя:** переход из `RunHome` в `Victory` начисляет `+1500 ₽` и `+250` рейтинга, `shifts_completed += 1`, `rare_mission_progress == 0`.
5. **Анти-повтор пула:** при `last_rare_mission = Some(Dubrovka)` следующий ролл из пула `[Dubrovka, Teamlead]` выбирает `Teamlead`.
6. **Миграция `storage.rs`:** старые 4- и 6-польные строки десериализуются без потерь; 7-польная строка сохраняет `last_rare_mission`.
7. **Регрессия Дубровки:** все 3 теста Дубровки (победа, взрыв Рафика, побег) продолжают проходить.

---

## 8. Validation and Diagnostics

- **Сборка:** `git push origin main` → зелёный GitHub Actions WASM-билд (`.github/workflows/pages.yml`, 0 ошибок и предупреждений).
- **Логирование (`info!`):**
  - `folomkin/rare: rolled <kind> (last=<prev>, forced=<bool>)`
  - `folomkin/teamlead: dialog node <n> choice <c> -> conviction=<v>, pressure=<p>`
  - `folomkin/teamlead: curfew started (70s), home=(<x>, <z>)`
  - `folomkin/teamlead: ending -> <ending>, burned=<rub>`
- **Быстрый тест в браузере (DevTools Console):**
  ```js
  localStorage.setItem("folomkin_life_dostavista_v1", "400;160;8;3000;2;400");
  localStorage.setItem("folomkin_life_force_rare_v1", "teamlead");
  location.reload();
  ```
  Проверить оба исхода: (1) диалог → отбиться → закатный спринт до маяка «ДОМ» → `+1500 ₽`, `+250` рейт., рейтинг обновлён; (2) диалог → сдаться или не успеть → заработок смены `0 ₽`, часы `DayCycle` снова идут нормально, баннер миссии больше не висит после рестарта.

---

## 9. Knowledge Map

| Шаг | Источник знаний | Уверенность |
| --- | --- | --- |
| Рефакторинг `rare_missions.rs` + общие модалки в `hud.rs` | Codebase (`dubrovka.rs`, `hud.rs`, `mod.rs`) | High |
| Лор и реплики тимлида | `folomkin.wiki/terms/timlid.html` + `events/vmr.html` + интервью | High |
| Выбор `PanelBlock` и 3D-маяк «ДОМ» | Codebase (`plan/layout.rs`, `dubrovka.rs`, `island/mod.rs`) | High |
| Управление закатом через `DayCycle` | Codebase (`env/lighting.rs`, `ui.rs`) | High |
| Откат `shift_earned` и синхронизация с `/api/leaderboard` | Codebase (`orders.rs`, `storage.rs`) + HostUp `server.py` | High |

---

## 10. Open Questions

- [ ] Все ключевые решения закрыты в интервью — **блокеров для старта реализации нет**.

---

## 11. Implementation Checklist

- [ ] **Шаг 1 (Подготовительный рефакторинг):** Расширить `src/folomkin/storage.rs` (`last_rare_mission` + `consume_forced_rare_mission`) и создать `src/folomkin/rare_missions.rs` (`RareMissionKind`, `RareMissionHub`, view-структуры).
- [ ] **Шаг 2 (Адаптация Дубровки):** Перевести `src/folomkin/dubrovka.rs` на работу под `RareMissionHub` (удалить собственный анлок/пул, добавить `dialog_view` / `ending_view` / `nav_view`).
- [ ] **Шаг 3 (Миссия «Тимлид»):** Реализовать `src/folomkin/teamlead.rs` (3-узловой диалог, выбор `PanelBlock` «ДОМ», 3D-маяк + вывеска, закатный таймер `70` сек с сохранением/восстановлением `DayCycle`, сгорание заработка смены при провале, unit-тесты).
- [ ] **Шаг 4 (Общие модалки и связка):** Обновить `src/folomkin/mod.rs`, `orders.rs`, `mobile.rs`, `hud.rs` на единый `ActiveModal::{RareDialog, RareEnding}` и переиспользуемые модалки/баннер/навигатор.
- [ ] **Шаг 5 (Деплой и проверка):** Коммит, пуш в `origin/main`, дождаться зелёного WASM-билда в GitHub Actions и проверить живой сайт.

---

### Журнал прохода рефайнмента (Fresh-Eyes Pass 1)
- **Добавлено:** анти-повтор (`last_rare_mission`) и детерминированный тестовый ключ `folomkin_life_force_rare_v1` — без них при 2 миссиях в пуле тестировать именно Тимлида в браузере было бы неудобно.
- **Уточнено:** откат `shift_earned` из `profile.total_earned` при провале + проверка совместимости с серверной монотонностью `folomkin.wiki/api/leaderboard`.
- **Уточнено:** восстановление `DayCycle` (`speed`, `paused`) не только в `finish()`, но и в `reset()` при рестарте/выходе в меню.
