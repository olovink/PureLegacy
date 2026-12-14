# Minecraft Bedrock 1.1.5 — протокол 113: полный справочник

Документ описывает протокол **Minecraft Bedrock / Pocket Edition 1.1.5**,
**protocol version 113**, как он реализован/зафиксирован в эталонных исходниках:

- PocketMine-MP 1.6.2, commit `2c6205e3f3b72d6f2bbe1b4499f0f4ba98efc86f`
  (`ProtocolInfo`, packet encode/decode, `Player` flow).
- RakLib `97d2faf6928014ff953922d030f67b1e8b046dd7` (RakNet session/frame/ACK/NACK).
- Nukkit 1.1.3 (`58628743`) — использовался как кросс-проверка версии.
- LiteCore-public (PocketMine-форк для 1.1.5) и Submarine — как эталоны layout'ов
  отдельных пакетов 113.

> Важно: PureLegacy — учебное/локальное ядро. Оно не предназначено для обхода
> проверок, античита или EULA сторонних серверов.

## Содержание

- [1. Идентификаторы протокола](#1-идентификаторы-протокола)
- [2. Транспорт RakNet](#2-транспорт-raknet)
- [3. MCPE Batch](#3-mcpe-batch)
- [4. Типы данных](#4-типы-данных)
- [5. Подключение и спавн](#5-подключение-и-спавн)
- [6. Формат чанка](#6-формат-чанка)
- [7. Каталог пакетов](#7-каталог-пакетов)
- [8. Назначение пакетов по группам](#8-назначение-пакетов-по-группам)
- [9. Итоги покрытия](#9-итоги-покрытия)
- [10. Реализация и ограничения](#10-реализация-и-ограничения)
- [11. Замечания](#11-замечания)

## 1. Идентификаторы протокола

| Параметр | Значение |
|---|---|
| MCPE protocol | `113` |
| Версия | `1.1.5` |
| RakNet protocol | `6` |
| RakNet magic | `00 ff ff 00 fe fe fe fe fd fd fd fd 12 34 56 78` |
| MTU (кламп в PureLegacy) | `1464` |
| Batch packet ID | `0xfe` |

## 2. Транспорт RakNet

- Unconnected ping: `0x01`/`0x02`, layout: `[id][pingID u64 BE][magic 16]`.
- Unconnected pong: `0x1c`, layout:
  `[id][pingID u64 BE][serverID u64 BE][magic 16][u16 BE strlen][motd]`.
- MOTD: `MCPE;<name>;113;1.1.5;<players>;<max>;<serverIdHex>;<serverName>;Survival;`.
- Open Connection Request 1: `0x05` + magic + protocol(6) + MTU padding.
- Open Connection Reply 1: `0x06` + magic + serverID + security(0) + mtu(u16 BE).
- Open Connection Request 2: `0x07` + magic + address + mtu + clientID.
- Open Connection Reply 2: `0x08` + magic + serverID + client address + mtu + security(0).
- Datagram: `0x80..0x8f` (обычно `0x84`), далее LE u24 sequence number, далее фреймы.
- ACK: `0xc0`; NACK: `0xa0`; записи: `u16 count`, затем для каждой записи
  single=`1`+u24 или range=`0`+u24 start+u24 end.
- Frame flags: `reliability = flags >> 5`, `hasSplit = flags & 0x10`.
- Reliability с message index: `{2,3,4,6,7}`. С order index+channel: `{1,3,4}`.
- Split: `count u32 BE`, `splitID u16 BE`, `index u32 BE`.
- Connected PING: `0x00` + u64 BE; PONG: `0x03` + u64 BE.
- Client connect: `0x09` (clientID, sendPing, useSecurity). Server handshake: `0x10`
  (address, systemIndex u16, 10 system addresses, sendPing, sendPong).
- Client handshake: `0x13` — подтверждение соединения; после него сессия
  считается connected.

## 3. MCPE Batch

- Внешний пакет: `0xfe` + payload.
- Payload — zlib-поток, внутри повторяются записи `[uvarint length][packet bytes]`.
- В PureLegacy декодер допускает raw fallback для не-zlib payload (удобно для
  отладки).

## 4. Типы данных

Протокол 113 не имеет единого формата полей: у каждого пакета своя схема.
Типы, которые встречаются в каталоге:

| Тип | Кодирование |
|---|---|
| `u8` / `bool` | 1 байт; `bool`: 0 или 1 |
| `u16 LE` / `i16 LE` | 2 байта little-endian |
| `i32 BE` | 4 байта big-endian (только `PlayStatus.status`) |
| `i32 LE` / `u32 LE` / `i64 LE` / `f32` | little-endian фиксированной ширины |
| `varint` / `varlong` | zigzag LEB128 (знаковое число) |
| `uvarint` / `uvarlong` | беззнаковый LEB128 |
| `string` | `uvarint` длина в байтах + UTF-8 |
| `blob` | `uvarint` длина + произвольные байты |
| `uuid` | 16 байт |
| `vec3f` | три `f32` LE |
| `blockPos` | `varint x`, `uvarint y`, `varint z` |
| `signedBlockPos` | `varint x`, `varint y`, `varint z` |
| `Item` | см. ниже |
| `metadata` | `uvarint count`, затем записи `uvarint key; uvarint type; value` |
| `NBT` | сырой NBT-поток без префикса длины (пакет сам знает, где он кончается) |

`Item` (слот инвентаря) в 113:

```text
varint id
если id <= 0: это air, остальных полей нет
varint aux          = (damage << 8) + count
i16 LE nbtLen       (-1 или 0 = без NBT)
nbtLen байт NBT
uvarint canPlaceCount;   string canPlaceOn[]
uvarint canDestroyCount; string canDestroy[]
```

`metadata` сущностей: `uvarint count`, затем записи `uvarint key`, `uvarint type`
и значение типа. Набор типов и константы ключей — в `crates/protocol/src/types.rs`.

## 5. Подключение и спавн

1. `Login (0x01)` — клиент.
2. Сервер: `PlayStatus(0 LOGIN_SUCCESS)` + `ResourcePacksInfo`.
3. Клиент: `ResourcePackClientResponse` status 3 (HAVE_ALL_PACKS).
4. Сервер: `ResourcePackStack`.
5. Клиент: `ResourcePackClientResponse` status 4 (COMPLETED).
6. Сервер: `StartGame`, `SetTime`, `SetSpawnPosition`, `SetDifficulty`,
   `AdventureSettings`, `SetCommandsEnabled`, `PlayerList ADD`.
7. Клиент: `RequestChunkRadius`.
8. Сервер: `ChunkRadiusUpdated` + `FullChunkData` для квадратного радиуса.
9. Сервер через ~400 мс: `PlayStatus(3 PLAYER_SPAWN)` + приветственный `Text`.

Особенности 1.1.5 / PM 1.6.2: по умолчанию (`auth-mode=offline`) подпись
Mojang/JWT не требуется; в `auth-mode=require-xbox` цепочка проверяется
криптографически (ES384, корень Mojang, затем client data). Encryption нет.
Login body: `u32 BE protocol`, `u8 edition`, `uvarint bodyLen`,
body = `u32 LE chainLen + chain JSON + u32 LE clientLen + client JWT`.

## 6. Формат чанка

```text
u8      subChunkCount
repeat subChunkCount:
  u8    storageVersion (0)
  4096  block IDs, index = (x << 8) | (z << 4) | y
  2048  block data nibbles
  2048  skylight nibbles
  2048  blocklight nibbles
256*u16 LE heightMap
256     biome IDs
u8      border block count (0)
varint  extra data count (0)
[optional NBT tile entities]
```

PureLegacy генерирует полноценный terrain-chunk (Java 1.12.2-like): переменное
число subchunk'ов, block ids/meta, heightMap по верхнему не-воздуху, биомы
protocol 113 и полный свет. Свет считается на worker'е: прямой sky light с
затуханием через прозрачные блоки, затем flood fill по прозрачным клеткам;
block light — от emissive-блоков (лава, glowstone, torch и т.п.). Затухание
берётся из `BlockInfo::light_filter`, непрозрачные блоки свет не пропускают.
Расчёт идёт по области 3x3 чанка с полем в 15 блоков вокруг центрального
чанка, поэтому свет корректно переходит через границы чанков; наружу
отдаётся только центральный чанк. Если соседний чанк ещё не сгенерирован
или не загружен из хранилища, сборка payload откладывается до следующего
тика, чтобы не запекать тёмную границу. Sky light полной яркости (15) идёт
вниз без затухания через полностью прозрачные блоки, как в vanilla.
После правки блока payload пересобирается, и его свет сравнивается с
предыдущим: сосед помечается dirty только если свет реально изменился в
зоне, откуда он может до него дойти.

## 7. Каталог пакетов

Разобраны все 93 пакета `0x01..0x5d` и внешний `Batch (0xfe)`:

- **Напр.** — типичное направление в 1.1.5; `⇄` означает, что пакет ходит в обе стороны.
- **Тело пакета** — поля после байта id.
- **B** — есть ли в PureLegacy сборщик (builder, исходящие данные).
- **P** — есть ли в PureLegacy разбор (parser, входящие данные).

| Hex | Пакет | Напр. | Тело пакета (payload после id) | B | P |
|---|---|:---:|---|:---:|:---:|
| 0x01 | Login | C→S | `u32 BE protocol`; `u8 edition`; `uvarint bodyLen`; body: `u32 LE chainLen`, chain JSON, `u32 LE clientLen`, client JWT | — | ✓ |
| 0x02 | PlayStatus | S→C | `i32 BE status` (0 login success, 1 failed client, 2 failed server, 3 player spawn) | ✓ | ✓ |
| 0x03 | ServerToClientHandshake | S→C | `string publicKey`; `string serverToken` | ✓ | ✓ |
| 0x04 | ClientToServerHandshake | C→S | **пусто** — только байт id | ✓ | ✓ |
| 0x05 | Disconnect | ⇄ | `bool hideScreen`; `string message` (только если `!hideScreen`) | ✓ | ✓ |
| 0x06 | ResourcePacksInfo | S→C | `bool mustAccept`; `u16 LE behaviorCount` + записи; `u16 LE resourceCount` + записи; запись: `string id`, `string version`, `i64 LE size`, ... | ✓ | — |
| 0x07 | ResourcePackStack | S→C | `bool mustAccept`; `uvarint behaviorCount` + `[string id, string version]`; `uvarint resourceCount` + `[string id, string version]` | ✓ | — |
| 0x08 | ResourcePackClientResponse | C→S | `u8 status`; `u16 LE count`; `string packIds[count]` | ✓ | ✓ |
| 0x09 | Text | ⇄ | `u8 type`; type 0/4/5: `string message`; type 1/3/6: `string source`, `string message`; type 2: `string message`, `uvarint n`, `string params[n]` | ✓ | ✓ |
| 0x0a | SetTime | S→C | `varint time` | ✓ | ✓ |
| 0x0b | StartGame | S→C | `varlong uniqueId`; `uvarlong runtimeId`; `varint gamemode`; `vec3f pos`; `f32 pitch`; `f32 yaw`; `varint seed`; `varint dimension`; `varint generator`; `varint worldGamemode`; `varint difficulty`; `blockPos spawn`; `bool achievementsDisabled`; `varint time`; `bool edu`; `f32 rain`; `f32 lightning`; `bool commandsEnabled`; `bool texturePacksRequired`; `uvarint rulesCount`; `string levelId`; `string worldName`; `string premiumTemplateId` | ✓ | — |
| 0x0c | AddPlayer | S→C | `uuid`; `string name`; `varlong uniqueId`; `uvarlong runtimeId`; `vec3f pos`; `vec3f motion`; `f32 pitch`; `f32 headYaw`; `f32 yaw`; `Item`; `metadata` | ✓ | — |
| 0x0d | AddEntity | S→C | `varlong uniqueId`; `uvarlong runtimeId`; `uvarint type`; `vec3f pos`; `vec3f motion`; `f32 pitch`; `f32 yaw`; `uvarint attrCount` + `[string name, f32 min, f32 value, f32 max]`; `metadata`; `uvarint linkCount` + `[varlong from, varlong to, u8 type]` | ✓ | ✓ |
| 0x0e | RemoveEntity | S→C | `varlong uniqueId` | ✓ | ✓ |
| 0x0f | AddItemEntity | S→C | `varlong uniqueId`; `uvarlong runtimeId`; `Item`; `vec3f pos`; `vec3f motion` | ✓ | — |
| 0x10 | AddHangingEntity | S→C | `varlong uniqueId`; `uvarlong runtimeId`; `blockPos`; `varint unknown` | ✓ | — |
| 0x11 | TakeItemEntity | S→C | `uvarlong targetRuntimeId`; `uvarlong itemRuntimeId` | ✓ | ✓ |
| 0x12 | MoveEntity | S→C | `uvarlong runtimeId`; `vec3f pos`; `u8 pitch`; `u8 headYaw`; `u8 yaw`; `bool onGround`; `bool teleported` | ✓ | ✓ |
| 0x13 | MovePlayer | ⇄ | `uvarlong runtimeId`; `vec3f pos`; `f32 pitch`; `f32 yaw`; `f32 headYaw`; `u8 mode`; `bool onGround`; `uvarlong ridingId`; если `mode == 2`: `i32 LE teleport1`, `i32 LE teleport2` | ✓ | ✓ |
| 0x14 | RiderJump | C→S | `varint unknown` | — | ✓ |
| 0x15 | RemoveBlock | C→S | `blockPos` | — | ✓ |
| 0x16 | UpdateBlock | S→C | `blockPos`; `uvarint blockId`; `uvarint mask` = `(flags << 4) OR blockData` | ✓ | ✓ |
| 0x17 | AddPainting | S→C | `varlong uniqueId`; `uvarlong runtimeId`; `blockPos`; `varint direction`; `string title` | ✓ | — |
| 0x18 | Explode | S→C | `vec3f pos`; `varint radius*32`; `uvarint count` + `signedBlockPos records[count]` | ✓ | — |
| 0x19 | LevelSoundEvent | ⇄ | `u8 sound`; `vec3f pos`; `varint extraData`; `varint pitch`; `bool unknown1`; `bool unknown2` | ✓ | ✓ |
| 0x1a | LevelEvent | S→C | `varint eventId`; `vec3f pos`; `varint data` | ✓ | ✓ |
| 0x1b | BlockEvent | S→C | `blockPos`; `varint case1`; `varint case2` | ✓ | — |
| 0x1c | EntityEvent | ⇄ | `uvarlong runtimeId`; `u8 event`; `varint data` | ✓ | ✓ |
| 0x1d | MobEffect | S→C | `uvarlong runtimeId`; `u8 eventId`; `varint effectId`; `varint amplifier`; `bool particles`; `varint duration` | ✓ | — |
| 0x1e | UpdateAttributes | S→C | `uvarlong runtimeId`; `uvarint count` + `[f32 min, f32 max, f32 value, f32 default, string name]` | ✓ | ✓ |
| 0x1f | MobEquipment | ⇄ | `uvarlong runtimeId`; `Item`; `u8 slot`; `u8 selectedSlot`; `u8 windowId` | ✓ | ✓ |
| 0x20 | MobArmorEquipment | ⇄ | `uvarlong runtimeId`; `Item[4]` | ✓ | ✓ |
| 0x21 | Interact | C→S | `u8 action`; `uvarlong target`; если `action == 3`: `vec3f pos` | — | ✓ |
| 0x22 | BlockPickRequest | C→S | `blockPos`; `bool addUserData`; `u8 hotbarSlot` | — | ✓ |
| 0x23 | UseItem | C→S | `blockPos`; `uvarint blockId`; `varint face`; `vec3f click`; `vec3f player`; `varint slot`; `Item` | — | ✓ |
| 0x24 | PlayerAction | C→S | `uvarlong runtimeId`; `varint action`; `blockPos`; `varint face` | — | ✓ |
| 0x25 | EntityFall | C→S | `uvarlong runtimeId`; `f32 fallDistance`; `bool unknown` | — | ✓ |
| 0x26 | HurtArmor | S→C | `varint health` | ✓ | — |
| 0x27 | SetEntityData | S→C | `uvarlong runtimeId`; `metadata` | ✓ | — |
| 0x28 | SetEntityMotion | S→C | `uvarlong runtimeId`; `vec3f motion` | ✓ | ✓ |
| 0x29 | SetEntityLink | S→C | `varlong from`; `varlong to`; `u8 linkType` | ✓ | ✓ |
| 0x2a | SetHealth | S→C | `varint health` | ✓ | ✓ |
| 0x2b | SetSpawnPosition | S→C | `varint spawnType`; `blockPos`; `bool forced` | ✓ | ✓ |
| 0x2c | Animate | ⇄ | `varint action`; `uvarlong runtimeId`; если `action & 0x80`: `f32` | ✓ | ✓ |
| 0x2d | Respawn | ⇄ | `vec3f pos` (в 113 без state/runtimeId) | ✓ | ✓ |
| 0x2e | DropItem | C→S | `u8 type`; `Item` | — | ✓ |
| 0x2f | InventoryAction | ⇄ | `uvarint actionId`; `Item`; `varint enchantmentId`; `varint enchantmentLevel` | ✓ | ✓ |
| 0x30 | ContainerOpen | S→C | `u8 windowId`; `u8 windowType`; `blockPos`; `varlong entityUniqueId` | ✓ | — |
| 0x31 | ContainerClose | ⇄ | `u8 windowId` | ✓ | ✓ |
| 0x32 | ContainerSetSlot | ⇄ | `u8 windowId`; `varint slot`; `varint hotbarSlot`; `Item`; `varint selectedSlot` | ✓ | ✓ |
| 0x33 | ContainerSetData | S→C | `u8 windowId`; `varint property`; `varint value` | ✓ | ✓ |
| 0x34 | ContainerSetContent | ⇄ | `uvarint windowId`; `varint targetEid`; `uvarint slotCount` + `Item[]`; `uvarint hotbarCount` + `varint[]` (hotbar только при `windowId == 0`) | ✓ | — |
| 0x35 | CraftingData | S→C | `uvarint recipeCount`; записи рецептов (типы 0..5); `bool cleanRecipes` | ✓ | ✓ |
| 0x36 | CraftingEvent | C→S | `u8 windowId`; `varint recipeType`; `uuid`; `uvarint inputCount` + `Item[]`; `uvarint outputCount` + `Item[]` | — | ✓ |
| 0x37 | AdventureSettings | ⇄ | `uvarint flags`; `uvarint userPermission` | ✓ | ✓ |
| 0x38 | BlockEntityData | ⇄ | `blockPos`; `NBT` | ✓ | ✓ |
| 0x39 | PlayerInput | C→S | `f32 motionX`; `f32 motionY`; `bool jumping`; `bool sneaking` | ✓ | ✓ |
| 0x3a | FullChunkData | S→C | `varint chunkX`; `varint chunkZ`; `blob chunkData` | ✓ | — |
| 0x3b | SetCommandsEnabled | S→C | `bool enabled` | ✓ | ✓ |
| 0x3c | SetDifficulty | ⇄ | `uvarint difficulty` | ✓ | ✓ |
| 0x3d | ChangeDimension | S→C | `varint dimension`; `vec3f pos`; `bool respawn` | ✓ | ✓ |
| 0x3e | SetPlayerGameType | ⇄ | `varint gamemode` | ✓ | ✓ |
| 0x3f | PlayerList | S→C | `u8 type`; `uvarint count`; ADD: `[uuid, varlong uniqueId, string name, string skinId, blob skin]`; REMOVE: `[uuid]` | ✓ | ✓ |
| 0x40 | SimpleEvent | S→C | `u16 LE eventType` | ✓ | ✓ |
| 0x41 | Event | ⇄ | `uvarlong playerRuntimeId`; `varint eventType`; `varint eventData` | ✓ | ✓ |
| 0x42 | SpawnExperienceOrb | ⇄ | `vec3f pos`; `varint amount` | ✓ | ✓ |
| 0x43 | ClientboundMapItemData | S→C | `varint mapId`; `uvarint typeFlags`; ENTITY: `uvarint count` + `varint eids[]`; TEXTURE или DECORATION: `u8 scale`; DECORATION: `uvarint count` + `[varint rot + img<<4, u8 x, u8 y, string label, u32 LE color]`; TEXTURE: `varint width`; `varint height`; `varint xOffset`; `varint yOffset`; `uvarint colors[]` | ✓ | — |
| 0x44 | MapInfoRequest | C→S | `varlong mapId` | — | ✓ |
| 0x45 | RequestChunkRadius | C→S | `varint radius` | — | ✓ |
| 0x46 | ChunkRadiusUpdated | S→C | `varint radius` | ✓ | ✓ |
| 0x47 | ItemFrameDropItem | C→S | `blockPos` | — | ✓ |
| 0x48 | ReplaceItemInSlot | S→C | `Item` | ✓ | — |
| 0x49 | GameRulesChanged | S→C | `uvarint count` + `[string name, uvarint type, value]`; value: `bool` / `uvarint` / `f32` | ✓ | — |
| 0x4a | Camera | S→C | `varint eid`; `varint eid` (в 113 одно и то же значение дважды) | ✓ | ✓ |
| 0x4b | AddItem | S→C | `Item` | ✓ | — |
| 0x4c | BossEvent | ⇄ | `varlong eid`; `uvarint type`; type 0: `string title`, `f32 health`, `u16 LE unknown`, `uvarint color`, `uvarint overlay`; type 1/3: `varlong playerEid`; type 2: —; type 4: `f32 health`; type 5: `string title`; type 6: `u16 LE unknown`, `uvarint color`, `uvarint overlay`; type 7: `uvarint color`, `uvarint overlay` | ✓ | ✓ |
| 0x4d | ShowCredits | ⇄ | `uvarlong eid`; `varint status` | ✓ | ✓ |
| 0x4e | AvailableCommands | S→C | `string commandsJson`; `string unknown` | ✓ | — |
| 0x4f | CommandStep | C→S | `string command`; `string overload`; `uvarint uvar1`; `uvarint currentStep`; `bool done`; `uvarlong clientId`; `string inputJson`; `string outputJson`; опционально origin: `string originType`, `uuid`, `string requestId`, `varlong playerUniqueId` | — | ✓ |
| 0x50 | CommandBlockUpdate | C→S | `bool isBlock`; если block: `blockPos`, `uvarint mode`, `bool redstone`, `bool conditional`, иначе: `uvarlong minecartEid`; `string command`; `string lastOutput`; `string name`; `bool trackOutput` | — | ✓ |
| 0x51 | UpdateTrade | S→C | `u8 windowId`; `u8 windowType`; `varint var1`; `varint var2`; `bool willing`; `varlong traderEid`; `varlong playerEid`; `string displayName`; `NBT offers` | ✓ | — |
| 0x52 | UpdateEquip | S→C | `u8 windowId`; `u8 windowType`; `varint slotCount`; `varlong uniqueId`; `NBT` | ✓ | — |
| 0x53 | ResourcePackDataInfo | S→C | `string packId`; `i32 LE maxChunkSize`; `i32 LE chunkCount`; `i64 LE compressedSize`; `string sha256` | ✓ | — |
| 0x54 | ResourcePackChunkData | S→C | `string packId`; `i32 LE chunkIndex`; `i64 LE progress`; `i32 LE dataLen`; `bytes data` | ✓ | — |
| 0x55 | ResourcePackChunkRequest | C→S | `string packId`; `i32 LE chunkIndex` | — | ✓ |
| 0x56 | Transfer | S→C | `string address`; `u16 LE port` | ✓ | ✓ |
| 0x57 | PlaySound | S→C | `string name`; `blockPos` (координаты умножаются на 8); `f32 volume`; `f32 pitch` | ✓ | — |
| 0x58 | StopSound | S→C | `string name`; `bool stopAll` | ✓ | — |
| 0x59 | SetTitle | S→C | `varint type`; `string text`; `varint fadeIn`; `varint stay`; `varint fadeOut` | ✓ | ✓ |
| 0x5a | AddBehaviorTree | S→C | `string behaviorTreeJson` | ✓ | — |
| 0x5b | StructureBlockUpdate | C→S | layout 113 не зафиксирован эталоном; кодека нет | — | — |
| 0x5c | ShowStoreOffer | S→C | `string offerId`; `bool showAll` (в 113; позже redirect byte) | ✓ | — |
| 0x5d | PurchaseReceipt | C→S | `uvarint count`; `string receipts[count]` | — | ✓ |
| 0xfe | Batch (внешний) | ⇄ | `zlib(payload)`; payload = повторяется `[uvarint len, packet bytes]` | ✓ | ✓ |

## 8. Назначение пакетов по группам

Смысл каждого пакета и его место в PureLegacy. Wire-поля и наличие кодеков —
в каталоге выше.

### Сессия, вход и ресурс-паки

- **`Login` (0x01, C→S)** — первый MCPE-пакет после установления RakNet-сессии:
  версия протокола, edition и две JWT-части (цепочка identity и client data).
  В 1.1.5 на этом этапе ещё нет шифрования. *PureLegacy:* разбирает wrapper и
  payload, проверяет `protocol == 113`; в `auth-mode=require-xbox` проверяет
  ES384-подписи цепочки и client data, иначе (offline) подпись не требует.
- **`PlayStatus` (0x02, S→C)** — статус входа: `0` login success, `1` failed
  client, `2` failed server, `3` player spawn. Сервер шлёт `0` после Login и `3`,
  когда мир и чанки готовы. *PureLegacy:* builder.
- **`ServerToClientHandshake` (0x03, S→C)** — начало шифрования: публичный ключ
  сервера и server token (JWT). *PureLegacy:* codec есть, но не отправляется:
  encryption удалён из ядра.
- **`ClientToServerHandshake` (0x04, C→S)** — пустой ответ клиента; после него
  сессия переходит на AES-256-CFB8. *PureLegacy:* принимается как no-op;
  login продолжается без шифрования.
- **`Disconnect` (0x05, ⇄)** — закрытие соединения с сообщением;
  `hideScreen=true` скрывает экран и текст. *PureLegacy:* builder S→C.
- **`ResourcePacksInfo` (0x06, S→C)** — список behavior/resource паков (id,
  версия, размер, hash); `mustAccept` заставляет клиент принять их.
  *PureLegacy:* builder с пустым списком.
- **`ResourcePackStack` (0x07, S→C)** — порядок применения паков поверх уже
  принятых. *PureLegacy:* builder с пустым стеком.
- **`ResourcePackClientResponse` (0x08, C→S)** — ответ клиента: `1` refused,
  `2` send packs, `3` have all packs, `4` completed, плюс список id паков.
  *PureLegacy:* parse status/packIds.
- **`ResourcePackDataInfo` (0x53, S→C)** — метаданные пака для скачивания:
  размер чанка, число чанков, полный размер и sha256. *PureLegacy:* builder.
- **`ResourcePackChunkData` (0x54, S→C)** — очередной кусок пака: packId,
  индекс чанка, прогресс и байты. *PureLegacy:* builder; используется в ответе
  на `ResourcePackChunkRequest` (пока с пустыми данными).
- **`ResourcePackChunkRequest` (0x55, C→S)** — клиент просит конкретный кусок
  пака по id и индексу. *PureLegacy:* parser; сервер отвечает
  `ResourcePackChunkData`.
- **`Transfer` (0x56, S→C)** — переадресация клиента на другой сервер
  (адрес + порт). *PureLegacy:* builder + `/transfer`.

### Старт мира и настройки

- **`StartGame` (0x0b, S→C)** — основной пакет входа в мир: id игрока,
  gamemode, позиция и поворот, seed, dimension, generator, difficulty, spawn,
  gamerules, levelId, имя мира и шаблон. *PureLegacy:* builder с фиксированными
  полями 113.
- **`SetTime` (0x0a, S→C)** — текущее время суток в тиках. *PureLegacy:*
  builder + `/time` (broadcast).
- **`SetSpawnPosition` (0x2b, S→C)** — точка спавна и позиция компаса;
  `spawnType` различает мировой и игровой спавн. *PureLegacy:* builder.
- **`SetDifficulty` (0x3c, ⇄)** — сложность `0..3`
  (peaceful/easy/normal/hard). *PureLegacy:* builder S→C + `/difficulty`.
- **`SetCommandsEnabled` (0x3b, S→C)** — глобально разрешает или запрещает
  команды. *PureLegacy:* builder.
- **`SimpleEvent` (0x40, S→C)** — простые события: `1` включить команды,
  `2` выключить. *PureLegacy:* builder + parse.
- **`GameRulesChanged` (0x49, S→C)** — изменения gamerules: bool, int или
  float значения. *PureLegacy:* builder.
- **`AdventureSettings` (0x37, ⇄)** — способности игрока (world immutable,
  PvP/PvM/MvP, auto jump, flight, no clip, world builder, flying, muted) и
  уровень прав (`normal/operator/host/automation/admin`). *PureLegacy:*
  builder S→C.
- **`ChangeDimension` (0x3d, S→C)** — переход в другое измерение с позицией и
  флагом respawn. *PureLegacy:* builder.
- **`SetPlayerGameType` (0x3e, ⇄)** — смена режима игры игрока.
- **`AvailableCommands` (0x4e, S→C)** — JSON-описание доступных команд:
  алиасы, описание, параметры и перегрузки. *PureLegacy:* builder; в текущем
  flow не отправляется.

### Чанки и блоки

- **`FullChunkData` (0x3a, S→C)** — готовый чанк: координаты X/Z и
  сериализованное тело (см. раздел 6). *PureLegacy:* builder + flat chunk
  generator.
- **`RequestChunkRadius` (0x45, C→S)** — клиент просит радиус прогрузки чанков.
  *PureLegacy:* parse.
- **`ChunkRadiusUpdated` (0x46, S→C)** — сервер подтверждает фактический
  радиус. *PureLegacy:* builder.
- **`UpdateBlock` (0x16, S→C)** — изменение одного блока: позиция, blockId,
  data и флаги (neighbors, network, no-graphic, priority). В gameplay пока не
  используется.
- **`RemoveBlock` (0x15, C→S)** — клиент сообщает о сломанном блоке одной
  позицией. *PureLegacy:* parser.
- **`PlayerAction` (0x24, C→S)** — действия игрока: начало/отмена/конец
  ломания, respawn, jump, sprint/sneak, glide, drop item и другие; несёт
  позицию блока и грань. *PureLegacy:* используется для break/respawn.
- **`UseItem` (0x23, C→S)** — использование предмета: клик по блоку (позиция,
  грань, точка клика), позиция игрока, слот и Item. *PureLegacy:* установка
  блока.
- **`BlockPickRequest` (0x22, C→S)** — «pick block»: позиция блока и целевой
  слот хотбара.
- **`BlockEvent` (0x1b, S→C)** — событие блока с двумя параметрами (например,
  открытие/закрытие сундука). *PureLegacy:* builder.
- **`BlockEntityData` (0x38, ⇄)** — NBT блок-сущности (сундук, табличка, печь,
  спавнер).
- **`ItemFrameDropItem` (0x47, C→S)** — выбросить предмет из item frame по
  позиции.

### Движение и состояние игрока

- **`MovePlayer` (0x13, ⇄)** — позиция, pitch/yaw/headYaw, режим
  (normal/reset/teleport), onGround и riding id; при teleport добавляются два
  int-поля. *PureLegacy:* parse C→S и builder S→C.
- **`Respawn` (0x2d, ⇄)** — точка возрождения. В 113 только `vec3f`; state и
  runtime id появились в более поздних протоколах. *PureLegacy:* respawn flow.
- **`EntityFall` (0x25, C→S)** — клиент сообщает высоту падения (используется
  для урона).
- **`PlayerInput` (0x39, C→S)** — ввод для транспорта: motionX/motionY и флаги
  прыжка/приседания.

### Сущности

- **`AddPlayer` (0x0c, S→C)** — добавить другого игрока: UUID, имя, id,
  позиция, скорость, повороты, предмет в руке и metadata. *PureLegacy:* builder;
  в текущем flow не отправляется.
- **`AddEntity` (0x0d, S→C)** — добавить сущность/моба: тип, позиция,
  скорость, атрибуты, metadata и связи. *PureLegacy:* builder для будущих
  мобов (E6).
- **`RemoveEntity` (0x0e, S→C)** — убрать сущность по unique id (despawn или
  выход из view). *PureLegacy:* используется при despawn/выходе из view.
- **`AddItemEntity` (0x0f, S→C)** — предмет, лежащий в мире: Item, позиция и
  скорость. *PureLegacy:* dropped items.
- **`AddHangingEntity` (0x10, S→C)** — висящая сущность (рамка): позиция и
  неизвестное поле. *PureLegacy:* builder.
- **`AddPainting` (0x17, S→C)** — картина: позиция, направление и название.
  *PureLegacy:* builder.
- **`TakeItemEntity` (0x11, S→C)** — кто-то подобрал предмет: target и item
  runtime id. *PureLegacy:* pickup.
- **`MoveEntity` (0x12, S→C)** — движение сущности: позиция, три байтовых угла,
  onGround и teleported. *PureLegacy:* движение item-сущностей (10 Hz).
- **`RiderJump` (0x14, C→S)** — прыжок всадника (сила прыжка).
- **`Animate` (0x2c, ⇄)** — анимация: swing, hurt, wake up, критический удар,
  rowing; при `action & 0x80` добавляется float (время гребли). *PureLegacy:*
  relay.
- **`EntityEvent` (0x1c, ⇄)** — событие сущности: hurt, death, respawn, fire,
  eating, критический эффект и т.п. с числовыми данными. *PureLegacy:*
  hurt/death/respawn.
- **`MobEffect` (0x1d, S→C)** — эффект зелья: add/modify/remove, id эффекта,
  amplifier, частицы и длительность. *PureLegacy:* builder.
- **`UpdateAttributes` (0x1e, S→C)** — атрибуты сущности: health, hunger,
  saturation, exhaustion, level, experience и др.
- **`MobEquipment` (0x1f, ⇄)** — предмет в руке моба/игрока: слот, hotbar-слот
  и окно.
- **`MobArmorEquipment` (0x20, ⇄)** — четыре слота брони.
- **`HurtArmor` (0x26, S→C)** — урон броне: оставшееся здоровье брони.
  *PureLegacy:* builder.
- **`SetEntityData` (0x27, S→C)** — metadata сущности (флаги, nametag, health,
  air и т.д.). *PureLegacy:* builder.
- **`SetEntityMotion` (0x28, S→C)** — импульс сущности (knockback, бросок).
  *PureLegacy:* builder.
- **`SetEntityLink` (0x29, S→C)** — связь «всадник/транспорт»: from, to и тип
  (remove/ride/passenger). *PureLegacy:* builder.
- **`SetHealth` (0x2a, S→C)** — текущее здоровье игрока. *PureLegacy:*
  health/death/respawn.
- **`DropItem` (0x2e, C→S)** — выброс предмета: тип (обычный дроп или
  «остаток») и Item. *PureLegacy:* создаёт item entity.
- **`SpawnExperienceOrb` (0x42, ⇄)** — сфера опыта: позиция и количество.
  *PureLegacy:* builder + parse.
- **`Camera` (0x4a, S→C)** — привязка камеры к сущности; в 113 id пишется
  дважды. *PureLegacy:* используется командой `/camera`.
- **`BossEvent` (0x4c, ⇄)** — boss bar: show/hide, register/unregister player,
  health percent, title и texture (fall-through по типам). *PureLegacy:*
  builder + parse.

### Инвентарь, контейнеры, крафт и торговля

- **`InventoryAction` (0x2f, ⇄)** — legacy-действие инвентаря: give/enchant
  предмета с id зачарования и уровнем. *PureLegacy:* builder + parse.
- **`ContainerOpen` (0x30, S→C)** — открыть окно контейнера: window id, тип,
  позиция блока и entity id.
- **`ContainerClose` (0x31, ⇄)** — закрыть окно по window id.
- **`ContainerSetSlot` (0x32, ⇄)** — положить Item в конкретный слот окна,
  с hotbar-слотом и выбранным слотом.
- **`ContainerSetData` (0x33, S→C)** — служебное свойство окна (например,
  прогресс печи или выбор в торговле). *PureLegacy:* builder.
- **`ContainerSetContent` (0x34, ⇄)** — полное содержимое окна: все слоты и
  хотбар (для инвентаря игрока).
- **`CraftingData` (0x35, S→C)** — таблица рецептов: shapeless, shaped,
  furnace, furnace data, multi, shulker box и флаг `cleanRecipes`.
  *PureLegacy:* builder (полный layout) + parse.
- **`CraftingEvent` (0x36, C→S)** — клиент применил рецепт: окно, тип, UUID,
  входные и выходные Item.
- **`ReplaceItemInSlot` (0x48, S→C)** — заменить предмет в слоте.
  *PureLegacy:* builder.
- **`AddItem` (0x4b, S→C)** — выдать предмет игроку. *PureLegacy:* builder.
- **`UpdateTrade` (0x51, S→C)** — окно торговли: id окна/типа, флаги, trader и
  player id, имя и NBT-список предложений. *PureLegacy:* builder.
- **`UpdateEquip` (0x52, S→C)** — экипировка сущности: окно, число слотов,
  unique id и NBT. *PureLegacy:* builder.

### Мир, звук, частицы и интерфейс

- **`Explode` (0x18, S→C)** — взрыв: позиция, радиус (`radius*32`) и список
  затронутых блоков. *PureLegacy:* builder.
- **`LevelEvent` (0x1a, S→C)** — мировое событие: частицы, звук, погода и т.п.
  с позицией и данными. *PureLegacy:* builder + parse.
- **`LevelSoundEvent` (0x19, ⇄)** — звук уровня: id звука, позиция, extra data,
  pitch и два bool. *PureLegacy:* builder + parse.
- **`PlaySound` (0x57, S→C)** — именованный звук в точке (координаты
  умножаются на 8), громкость и pitch. *PureLegacy:* builder + `/playsound`.
- **`StopSound` (0x58, S→C)** — остановить звук по имени или все сразу.
  *PureLegacy:* builder + `/stopsound`.
- **`SetTitle` (0x59, S→C)** — титры: clear/reset/title/subtitle/action bar/times
  с текстом и длительностями. *PureLegacy:* builder + `/title`.
- **`ClientboundMapItemData` (0x43, S→C)** — данные карты: map id, флаги,
  entity id, декорации, текстура и цвета. *PureLegacy:* builder (упрощённый и
  полный layout).
- **`MapInfoRequest` (0x44, C→S)** — клиент просит данные карты по id.
- **`Interact` (0x21, C→S)** — взаимодействие с сущностью: действия
  (attack, interact, leave vehicle и т.п.), target id; для interact action 3
  идёт позиция. *PureLegacy:* частичный parse.
- **`ShowCredits` (0x4d, ⇄)** — показать/завершить титры финала. *PureLegacy:*
  builder/parser + `/credits`.

### Чат, команды и служебное

- **`Text` (0x09, ⇄)** — текст: raw, chat, translation, popup, tip, system,
  whisper; формат зависит от type. *PureLegacy:* частичный parse (type 0/1) и
  build raw/chat.
- **`PlayerList` (0x3f, S→C)** — список игроков: ADD с UUID, именем, skin
  id/skin, REMOVE по UUID. *PureLegacy:* ADD builder.
- **`Event` (0x41, ⇄)** — клиентское событие игрока: тип и данные
  (диагностические события в PureLegacy). *PureLegacy:* builder + parse.
- **`CommandStep` (0x4f, C→S)** — выполнение команды клиентом: command,
  overload, шаг, JSON входа/выхода и origin (тип, UUID, request id, player id).
- **`CommandBlockUpdate` (0x50, C→S)** — настройка command block или
  minecart-command-block: режим, redstone/conditional, команда, вывод и имя.
- **`AddBehaviorTree` (0x5a, S→C)** — JSON behavior tree для мобов.
  *PureLegacy:* builder.
- **`ShowStoreOffer` (0x5c, S→C)** — предложение магазина: offer id и
  `showAll` (в 113; позже redirect byte). *PureLegacy:* builder.
- **`PurchaseReceipt` (0x5d, C→S)** — чеки покупок от клиента.
- **`StructureBlockUpdate` (0x5b, C→S)** — обновление structure block; layout
  113 не зафиксирован эталоном, кодека нет.
- **`Batch` (0xfe, ⇄)** — внешний контейнер: zlib-поток из
  `[uvarint len, packet bytes]`. *PureLegacy:* zlib encode/decode + raw fallback.

## 9. Итоги покрытия

«Данные для отправки» здесь означают, что у пакета есть тело помимо байта id и
что PureLegacy умеет его собрать (`B = ✓`).

- **Пустое тело** только у `ClientToServerHandshake (0x04)`; `Batch (0xfe)` —
  внешний контейнер с непрозрачным zlib-payload.
- **Сборщик есть у 75 пакетов + Batch** (76 `B = ✓`): `PlayStatus`,
  `ServerToClientHandshake`, `ClientToServerHandshake`, `Disconnect`,
  `ResourcePacksInfo`, `ResourcePackStack`, `ResourcePackClientResponse`, `Text`,
  `SetTime`, `StartGame`, `AddPlayer`, `AddEntity`, `RemoveEntity`,
  `AddItemEntity`, `AddHangingEntity`, `TakeItemEntity`, `MoveEntity`,
  `MovePlayer`, `UpdateBlock`, `AddPainting`, `Explode`, `LevelSoundEvent`,
  `LevelEvent`, `BlockEvent`, `EntityEvent`, `MobEffect`, `UpdateAttributes`,
  `MobEquipment`, `MobArmorEquipment`, `HurtArmor`, `SetEntityData`,
  `SetEntityMotion`, `SetEntityLink`, `SetHealth`, `SetSpawnPosition`, `Animate`,
  `Respawn`, `InventoryAction`, `ContainerOpen`, `ContainerClose`,
  `ContainerSetSlot`, `ContainerSetData`, `ContainerSetContent`, `CraftingData`,
  `AdventureSettings`, `BlockEntityData`, `PlayerInput`, `FullChunkData`,
  `SetCommandsEnabled`, `SetDifficulty`, `ChangeDimension`,
  `SetPlayerGameType`, `PlayerList`, `SimpleEvent`, `Event`,
  `SpawnExperienceOrb`, `ClientboundMapItemData`, `ChunkRadiusUpdated`,
  `ReplaceItemInSlot`, `GameRulesChanged`, `Camera`, `AddItem`, `BossEvent`,
  `ShowCredits`, `AvailableCommands`, `UpdateTrade`, `UpdateEquip`,
  `ResourcePackDataInfo`, `ResourcePackChunkData`, `Transfer`, `PlaySound`,
  `StopSound`, `SetTitle`, `AddBehaviorTree`, `ShowStoreOffer`, `Batch`.
- **Сборщика нет у 18 входящих пакетов**: `Login`, `RiderJump`, `RemoveBlock`,
  `Interact`, `BlockPickRequest`, `UseItem`, `PlayerAction`, `EntityFall`,
  `DropItem`, `CraftingEvent`, `MapInfoRequest`, `RequestChunkRadius`,
  `ItemFrameDropItem`, `CommandStep`, `CommandBlockUpdate`,
  `ResourcePackChunkRequest`, `StructureBlockUpdate`, `PurchaseReceipt`.
  Сервер их только принимает.
- **Разбор (`P = ✓`) есть у 64 пакетов + Batch** (65): все входящие выше, кроме
  `StructureBlockUpdate`, плюс двусторонние `PlayStatus`,
  `ServerToClientHandshake`, `ClientToServerHandshake`, `Disconnect`, `Text`,
  `SetTime`, `AddEntity`, `RemoveEntity`, `TakeItemEntity`, `MoveEntity`,
  `MovePlayer`, `UpdateBlock`, `LevelSoundEvent`, `LevelEvent`, `EntityEvent`,
  `UpdateAttributes`, `MobEquipment`, `MobArmorEquipment`, `SetEntityMotion`,
  `SetEntityLink`, `SetHealth`, `SetSpawnPosition`, `Animate`, `Respawn`,
  `InventoryAction`, `ContainerClose`, `ContainerSetSlot`, `ContainerSetData`,
  `CraftingData`, `AdventureSettings`, `BlockEntityData`, `PlayerInput`,
  `SetCommandsEnabled`, `SetDifficulty`, `ChangeDimension`,
  `SetPlayerGameType`, `PlayerList`, `SimpleEvent`, `Event`,
  `SpawnExperienceOrb`, `ChunkRadiusUpdated`, `Camera`, `BossEvent`,
  `ShowCredits`, `SetTitle`, `Transfer`.
- **Без разбора (29)**: `ResourcePacksInfo`, `ResourcePackStack`, `StartGame`,
  `AddPlayer`, `AddItemEntity`, `AddHangingEntity`, `AddPainting`, `Explode`,
  `BlockEvent`, `MobEffect`, `HurtArmor`, `SetEntityData`, `ContainerOpen`,
  `ContainerSetContent`, `FullChunkData`, `ClientboundMapItemData`,
  `ReplaceItemInSlot`, `GameRulesChanged`, `AddItem`, `AvailableCommands`,
  `UpdateTrade`, `UpdateEquip`, `ResourcePackDataInfo`,
  `ResourcePackChunkData`, `PlaySound`, `StopSound`, `AddBehaviorTree`,
  `StructureBlockUpdate`, `ShowStoreOffer`. Это исходящие пакеты; парсер им
  нужен только для тестов/round-trip.
- **Итого**: 47 пакетов имеют и builder, и parser; у `StructureBlockUpdate`
  нет ни того, ни другого; остальные покрыты одной стороной.

## 10. Реализация и ограничения

- **Безопасность/легитимность**: код предназначен для собственного локального
  ядра. Нет логики подмены/спуфинга пакетов для обхода античита или EULA чужих
  серверов.
- **Login**: парсится login wrapper и JWT payload; проверяется
  `protocol == 113`. `protocol::login::verify` проверяет ES384-подписи всех
  звеньев цепочки, связку `identityPublicKey` → следующее звено, подпись
  client data и сроки `nbf`/`iat`/`exp`, а также якорит цепочку на корневом
  ключе Mojang. В offline-режиме (по умолчанию) непроверяемая цепочка
  принимается как в 1.1.5; в `auth-mode=require-xbox` логин без цепочки,
  подписанной Mojang, и без корректных `identity`/`XUID` отклоняется.
  Encryption (`ServerToClientHandshake`/`ClientToServerHandshake`,
  AES-256-CFB8) удалён из ядра; handshake-пакеты принимаются как no-op.
- **StartGame**: поля соответствуют PM 1.6.2 порядку для 113
  (`entityUniqueId`, `runtimeId`, `gamemode`, `pos`, `pitch/yaw`, `seed=-1`,
  `dimension=0`, `generator=1`, `worldGamemode`, `difficulty`, `spawn`,
  `achievementsDisabled`, `dayCycleStopTime=-1`, `edu`, `rain/lightning`,
  `commandsEnabled`, `isTexturePacksRequired`, `gameRules count`, `levelId`,
  `worldName`, `premiumWorldTemplateId`, `unknownBool`, `currentTick i64 LE`).
- **MovePlayer**: wire layout 113 — runtimeId, pos, pitch, yaw, bodyYaw, mode,
  onGround, ridingEid, optional teleport int1/int2.
- **MoveEntity**: wire layout 113 — runtimeId, pos, pitch byte, headYaw byte,
  yaw byte, onGround bool, teleported bool (без flags-байта; порядок
  pitch/headYaw/yaw как в PM 1.6.2).
- **PlayerList ADD**: `type=0`, count,
  `[uuid 16 wire][varlong uniqueId][string name][string skinId][blob skin]`.
- **Chunk**: сериализация совместима с PM 1.6.2
  `Chunk::networkSerialize()`/`SubChunk::networkSerialize()` для простого
  плоского мира.
- **Реализовано в gameplay-flow**: вход/спавн, chunk streaming, движение,
  teleport/respawn, ломание/установка блоков, inventory/hotbar sync, entity
  core + dropped items (дроп/физика/подбор/despawn), команды, permissions,
  query/RCON, сохранение мира и игроков.
- **Ещё не реализовано**: мобы/AI, combat с мобами и бронёй,
  голод/регенерация, крафт, block entities. Шифрование удалено из ядра;
  Xbox-цепочка проверяется в `auth-mode=require-xbox`.
  План — в [`gameplay-roadmap.md`](gameplay-roadmap.md).

## 11. Замечания

- `ResourcePackChunkData (0x54)`: эталон 113 кодирует данные как
  `i32 LE длина + bytes`, а не `uvarint` длину. Сборщик в PureLegacy приведён
  к формату 113 (`crates/protocol/src/packets.rs`,
  тест `resource_pack_chunk_data_uses_le_i32_length`).
- `StructureBlockUpdate (0x5b)`: в эталоне 113 нет определённого layout, поэтому
  пакет не входит в `ids::is_clientbound_only` и не имеет кодека. Если клиент
  пришлёт его, содержимое не разбирается.
- `ContainerSetSlot (0x32)`: эталон пишет `selectedSlot` одним байтом;
  PureLegacy пишет `varint`. Для значений `< 128` представление совпадает,
  но при больших значениях провод разойдётся.
- `BlockPickRequest (0x22)`: в PureLegacy после позиции читаются
  `bool addUserData` + `u8 hotbarSlot` (как в PocketMine 1.6.2); LiteCore
  читает только один байт. Это расхождение самих эталонов, а не каталога.
- `Camera (0x4a)`: в 113 один и тот же entity id пишется два раза `varint`;
  это не ошибка каталога.
