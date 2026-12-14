# PureLegacy — gameplay/entity roadmap (Bedrock 1.1.5, protocol 113)

Документ фиксирует текущее состояние gameplay-слоя и порядок дальнейшей работы.
Ориентир — поведение PocketMine-MP 1.6.2 / Bedrock 1.1.5, без выхода за пределы
protocol 113 (новые поля, палитры и Data3D не используются).

## Текущее состояние

### Мир и чанки

- Java 1.12.2-совместимый worldgen: полный реестр биомов Java 1.12.2
  (62 id, включая jungle, deep ocean, void и mutated-варианты),
  пещеры, руды, деревья, decoration, структуры (dungeon/mineshaft/temple/monument), вода/лава.
- LiteCore-подобный `ChunkPipeline`: `Generated` → `Populated`, 3x3 locks,
  поколения/`stale` защита, bounded population queue.
- Асинхронные worker'ы: генерация, population, сборка network payload,
  write-behind сохранение.
- Network chunk payload: реальные block ids/meta, heightmap, биомы,
  **sky/block light** с сэмплированием 3x3 соседних чанков (свет корректен на
  границах чанков, соседи пересобираются только при реальном изменении света).
- Bedrock LevelDB: `0x2f`, `0x2d`, `0x76` v4, `0x36` FinalizedState;
  runtime-правки хранятся как mod-записи поверх сгенерированной базы.

### Игрок

- Login/resource-pack flow, StartGame/spawn, chunk streaming с prefetch,
  backpressure и dirty-resend.
- Шифрование соединения при `encryption=true`: ECDH P-384 → HKDF-SHA256 →
  AES-256-CFB8 (отдельный поток на каждое направление).
- Movement (`MovePlayer`), teleport (`/tp`, `/spawn`) и respawn идут через
  единый authoritative-путь: clamp → chunk-view reorder → MovePlayer+Respawn.
- Block break/place, tool durability, inventory/hotbar sync, held item.
- Creative-окно (`ContainerSetContent` 121) заполняется эталонным списком
  предметов 1.1.5 (`vanilla_data.rs`), поэтому в креативе доступны настоящие
  предметы, а не пустой список.
- Таблица крафта и рецепты печи тоже сгенерированы из эталонных `recipes.json`
  (`vanilla_data.rs`); сопоставление поддерживает wildcard-варианты (`damage = -1`).
- Верстак (3x3): окно открывается по ПКМ, сетка хранится на сервере, крафт идёт
  из сетки, при закрытии предметы возвращаются в инвентарь.
- Commands, permissions/op, gamemode, chat/console, query, RCON.
- i18n: `language=auto|en|ru` в `server.properties`/`pure.yml` (auto = локаль ОС),
  каталоги `en`/`ru`, сообщения команд, чата, `/help` и `/status` через ключи
  (`server.t`/`tf`).
- Persistence игрока в LevelDB (`player:<lowercase name>`).

### Сущности (E1 + E2)

- `EntityManager`: монотонные unique/runtime id, chunk-индекс, per-player
  `known` набор, dirty-дифф видимости по `sent_chunks`.
- Dropped item entities: `DropItem`, дроп при разрушении блока, гравитация,
  коллизия, покой на земле, авто-подбор, `TakeItemEntity` + `RemoveEntity`,
  despawn через 5 минут.
- Подбор атомарный: стак попадает в инвентарь целиком или остаётся в мире;
  учитываются существующие стаки и свободные слоты (max stack 64).
- Видимость: `AddItemEntity` только после отправки чанка, `RemoveEntity` при
  выходе чанка из view; движение (`MoveEntity`) — только знающим игрокам.
- Поблизости лежащие одинаковые стаки item entity могут сливаться в один.
- Без NBT у item entity.
- Persistence: chest minecarts сохраняются в LevelDB (`ent:`-записи по чанкам)
  и восстанавливаются при старте; dropped items не сохраняются (как в vanilla).
- Chest minecarts: спавнятся в шахтах на рельсах с лутом (таблица abandoned
  mineshaft), открываются правым кликом (`ContainerOpen`/`ContainerSetContent`),
  обмен предметами идёт через общую transaction group с инвентарём игрока,
  ломаются ударом и рассыпают остаток.
- Блочные контейнеры (сундук, печь, раздатчик, выбрасыватель, воронка, варочная
  стойка, музыкальный блок): содержимое хранится в блок-сущностях и сохраняется
  в LevelDB (`be:` ключи), окна открываются по ПКМ, при разрушении блока
  содержимое выпадает. Печь тикает: топливо по эталонной таблице 1.1.5, плавка
  по `FURNACE_RECIPES`, прогресс окна через `ContainerSetData` (0 — плавка,
  1 — огонь), переход block id 61 ↔ 62. Прогресс горения/плавки хранится в
  памяти и сбрасывается при перезапуске сервера (содержимое печи сохраняется).
  Воронка и варочная стойка пока не тикают.

### Кодеки и gameplay

Полный статус каждого пакета (направление, payload, builder/parser) ведётся в
[`protocol-113.md`](protocol-113.md) и не дублируется здесь. Наличие кодека не
означает, что действие включено в gameplay-flow: неподдержанные операции пока
только разбираются и игнорируются либо явно отмечаются как неподдержанные.

Уже включены в gameplay: `SetTime`, `SetDifficulty`, `PlaySound`, `StopSound`,
`SetTitle`, `ShowCredits`, `Transfer`, `SetEntityMotion` (melee-knockback) и
`Camera` (`/camera`).

Готовы в protocol-крейте, но ещё не включены в gameplay: `AddEntity` (мобы),
`SetEntityLink`, `HurtArmor`, `ChangeDimension`, `GameRulesChanged`,
`SpawnExperienceOrb`, `SetEntityData`, `Container*`, `CraftingData`, а также
парсеры `Interact`, `ContainerSetSlot`, `MobArmorEquipment`.

## Порядок работ

### E1. Entity core (фундамент) — базово готово

Цель: одна сущность (например, dropped item или моб) корректно появляется,
двигается, исчезает и видна всем игрокам в радиусе.

- [x] `EntityIdAllocator` (unique id + runtime id, монотонный, без коллизий).
- [x] `Entity` + `EntityKind` (item; metadata — точка расширения для мобов).
- [x] `EntityManager`: spawn/remove/tick, индекс `chunk -> entities`,
  per-player `known` и дифф видимости.
- [x] Протокол: `AddItemEntity` при входе в view, `RemoveEntity` при выходе
  и despawn, `MoveEntity` для движения.
- [ ] `SetEntityData`/`SetEntityMotion`/`AddEntity` для мобов — вместе с E6.
- [x] Broadcast только знающим игрокам, без дублей при повторном reorder.

Критерий готовности: тестовая сущность появляется/двигается/исчезает у двух
клиентов без утечек и без пакетов на сущности вне радиуса. (Покрыто
юнит-тестами видимости/removal.)

### E2. Item entities, drops и pickup — базово готово

- [x] `DropItem` → `AddItemEntity` с начальной скоростью.
- [x] Физика: гравитация, drag, коллизия с землёй, покой.
- [x] Merge одинаковых стаков рядом (только пока предмет не отправлен игрокам).
- [x] `TakeItemEntity` + атомарная выдача в inventory (стак целиком).
- [x] Despawn по таймеру (5 минут).
- [x] Дроп из блоков для базовой таблицы (камень/земля/руды/логи; без
  loot-таблиц и chance-based дропа).

Критерий готовности: сломанный блок может выдать предмет; предмет можно
подобрать; при полном инвентаре предмет остаётся в мире.

### E3. Health, damage, death/respawn — базово готово

- [x] `health`/`dead` в Player, `SetHealth`, стартовый health при spawn.
- [x] Урон от падения (порог 3 блока, 1 за блок; без телепортов и
  creative/spectator), лава (10/11) и void (`y < -8`) — 4 урона каждые 0.5 с.
- [x] `EntityEvent` hurt/death + `SetHealth(0)`.
- [x] Смерть: блокировка movement/действий, дроп инвентаря item-сущностями,
  `Respawn` event, сброс combat-состояния и возврат на spawn.
- [ ] Голод/сатурация и регенерация.
- [ ] Броня (`HurtArmor`) и урон от мобов/кактуса.

Критерий готовности: падение с высоты наносит урон, смерть и respawn не
оставляют игрока в «мёртвом» состоянии и не ломают chunk view. (Покрыто
юнит-тестами fall damage и reset combat-состояния.)

### E4. Inventory, containers, crafting

1. [x] Полная модель стака (id/meta/count, max stack, damage): per-item лимиты
   1.1.5 в `player/stack.rs`, учитываются при подборе, слиянии дропа и в
   транзакциях.
2. [x] `InventoryAction` (pickup/place/swap/drop), защита от рассинхрона:
   клиентские `ContainerSetSlot` проходят через transaction group с проверкой
   баланса; legacy `InventoryAction` отклоняется с ресинхронизацией.
3. [x] `ContainerSetSlot`/`ContainerSetContent`/`ContainerSetData` для сундуков,
   печей, крафта: окна контейнеров и верстака; печь шлёт прогресс через
   `ContainerSetData`.
4. [x] `CraftingData` + `CraftingEvent`: рецепты 1.1.5, проверка ингредиентов.
5. [x] Armor slots (`HurtArmor`, `MobArmorEquipment`) и прочность брони:
   поглощение урона по очкам брони, износ при попадании, `HurtArmor`, выпадение
   брони при смерти.

Критерий готовности: перенос предметов в инвентаре и сундуке не теряет и не
дублирует предметы; простой крафт (доски/палки/верстак) работает.

### E5. Block entities и мир

1. `BlockEntityData` (сундуки, таблички, спавнеры, печи) + NBT.
2. `UpdateBlock` flags: neighbors, network, no-graph-update.
3. `BlockEvent` (сундук открыт/закрыт, поршни — позже).
4. Гравитация блоков (песок/гравий), течение жидкостей — упрощённо.
5. `LevelEvent`/`LevelSoundEvent` для разрушения/установки.

Критерий готовности: сундук хранит содержимое после рестарта; установка блока
корректно обновляет соседей у всех клиентов.

### E6. Mobs и AI (после E1–E3)

1. Spawn rules по биому/свету/высоте (hostile/passive).
2. Простой AI: wander, look, panic, attack; pathfinding по сетке.
3. Метадата мобов (health, variant, flags), `MobEquipment`.
4. Ограничение количества сущностей и тик-бюджет.

Критерий готовности: несколько мобов живут в мире, не нагружают tick выше
бюджета и корректно деспавнятся вне радиуса.

### E7. Persistence и восстановление

1. Сериализация entities в LevelDB (отдельный префикс/ключи, версия схемы).
2. Восстановление item entities только при необходимости (или despawn при
   загрузке, как в vanilla для dropped items).
3. Миграция старых миров: отсутствие entity-ключей не должно ломать загрузку.

## Порядок включения протокола

| Этап | Пакеты |
|---|---|
| E1 | `AddEntity`, `RemoveEntity`, `MoveEntity`, `SetEntityMotion`, `SetEntityData` |
| E2 | `AddItemEntity`, `TakeItemEntity`, `DropItem` (parse), `SetEntityMotion` |
| E3 | `SetHealth`, `HurtArmor`, `EntityEvent`, `Respawn`, `EntityFall` (parse) |
| E4 | `InventoryAction`, `ContainerSetSlot/Content/Data`, `CraftingData/Event` |
| E5 | `BlockEntityData`, `UpdateBlock`, `BlockEvent`, `LevelEvent`, `LevelSoundEvent` |
| E6 | `AddEntity` (mob types), `MobEquipment`, `MobArmorEquipment`, `EntityEvent` |

## Ограничения и правила

- Только protocol 113: без paletted subchunks, Data3D, новых entity metadata
  ключей и полей StartGame из более поздних версий.
- Любая сетевая запись — из main-thread tick; тяжёлая работа (NBT, генерация,
  сериализация) — в worker'ах.
- Нельзя ломать совместимость `world/db`: новые ключи только с новыми
  префиксами/версиями, старые чанки читаются как раньше.
- Профилировать после каждого этапа: `PURELEGACY_PROFILE=1`, `/profiler`.
- Streaming-инвариант: сущность не отправляется игроку, пока чанк не отправлен,
  и удаляется при выходе чанка из view.

## Ближайший практический шаг

E1–E4 уже дают видимый результат: предметы падают, лежат в мире и подбираются,
работают health/damage/death/respawn, броня поглощает урон и изнашивается,
печь плавит, а entity-инфраструктура готова для мобов и combat.

Дальше по приоритету:

1. **E5**: block entities (сундуки/таблички) и `UpdateBlock` с обновлением
   соседей; воронка и варочная стойка.
2. **E6**: первые мобы на готовом `EntityManager` + простой AI.
3. **E7**: сохранение и восстановление сущностей.

Профилировать после каждого этапа: `PURELEGACY_PROFILE=1`, `/profiler`.
