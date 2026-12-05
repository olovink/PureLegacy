# Minecraft Bedrock 1.1.5 — Protocol 113 (полный список пакетов)

Документ описывает протокол **Minecraft Bedrock / Pocket Edition 1.1.5**, **protocol version 113**, как он реализован/зафиксирован в эталонных исходниках:

- PocketMine-MP 1.6.2, commit `2c6205e3f3b72d6f2bbe1b4499f0f4ba98efc86f` (`ProtocolInfo`, packet encode/decode, `Player` flow).
- RakLib `97d2faf6928014ff953922d030f67b1e8b046dd7` (RakNet session/frame/ACK/NACK).
- Nukkit 1.1.3 (`58628743`) — использовался как кросс-проверка версии.

> Важно: PureLegacy — учебное/локальное ядро. Оно не предназначено для обхода проверок, античита или EULA сторонних серверов.

## Идентификаторы протокола

| Параметр | Значение |
|---|---|
| MCPE protocol | `113` |
| Версия | `1.1.5` |
| RakNet protocol | `6` |
| RakNet magic | `00 ff ff 00 fe fe fe fe fd fd fd fd 12 34 56 78` |
| MTU (кламп в PureLegacy) | `1464` |
| Batch packet ID | `0xfe` |

## RakNet / фреймы

- Unconnected ping: `0x01`/`0x02`, layout: `[id][pingID u64 BE][magic 16]`.
- Unconnected pong: `0x1c`, layout: `[id][pingID u64 BE][serverID u64 BE][magic 16][u16 BE strlen][motd]`.
- MOTD: `MCPE;<name>;113;1.1.5;<players>;<max>;<serverIdHex>;<serverName>;Survival;`.
- Open Connection Request 1: `0x05` + magic + protocol(6) + MTU padding.
- Open Connection Reply 1: `0x06` + magic + serverID + security(0) + mtu(u16 BE).
- Open Connection Request 2: `0x07` + magic + address + mtu + clientID.
- Open Connection Reply 2: `0x08` + magic + serverID + client address + mtu + security(0).
- Datagram: `0x80..0x8f` (обычно `0x84`), далее LE u24 sequence number, далее фреймы.
- ACK: `0xc0`; NACK: `0xa0`; записи: `u16 count`, затем для каждой записи single=`1`+u24 или range=`0`+u24 start+u24 end.
- Frame flags: `reliability = flags >> 5`, `hasSplit = flags & 0x10`.
- Reliability с message index: `{2,3,4,6,7}`. С order index+channel: `{1,3,4}`.
- Split: `count u32 BE`, `splitID u16 BE`, `index u32 BE`.
- Connected PING: `0x00` + u64 BE; PONG: `0x03` + u64 BE.
- Client connect: `0x09` (clientID, sendPing, useSecurity). Server handshake: `0x10` (address, systemIndex u16, 10 system addresses, sendPing, sendPong).
- Client handshake: `0x13` — подтверждение соединения; после него сессия считается connected.

## MCPE Batch

- Внешний пакет: `0xfe` + payload.
- Payload — zlib-поток, внутри повторяются записи `[uvarint length][packet bytes]`.
- В PureLegacy декодер допускает raw fallback для не-zlib payload (удобно для отладки).

## Login / spawn flow (PureLegacy)

1. `Login (0x01)` — клиент.
2. Сервер: `PlayStatus(0 LOGIN_SUCCESS)` + `ResourcePacksInfo`.
3. Клиент: `ResourcePackClientResponse` status 3 (HAVE_ALL_PACKS).
4. Сервер: `ResourcePackStack`.
5. Клиент: `ResourcePackClientResponse` status 4 (COMPLETED).
6. Сервер: `StartGame`, `SetTime`, `SetSpawnPosition`, `SetDifficulty`, `AdventureSettings`, `SetCommandsEnabled`, `PlayerList ADD`.
7. Клиент: `RequestChunkRadius`.
8. Сервер: `ChunkRadiusUpdated` + `FullChunkData` для квадратного радиуса.
9. Сервер через ~400 мс: `PlayStatus(3 PLAYER_SPAWN)` + приветственный `Text`.

Особенности 1.1.5/PM 1.6.2: без Mojang JWT signature verification, без encryption. Login body: `u32 BE protocol`, `u8 edition`, `uvarint bodyLen`, body = `u32 LE chainLen + chain JSON + u32 LE clientLen + client JWT`.

## Chunk format (network)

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

PureLegacy генерирует полноценный terrain-chunk (Java 1.12.2-like): переменное число subchunk'ов,
block ids/meta, heightMap по верхнему не-воздуху, биомы protocol 113 и базовый свет.
Свет считается на worker'е: прямой sky light с затуханием через прозрачные блоки,
затем flood fill по прозрачным клеткам; block light — от emissive-блоков (лава,
glowstone, torch и т.п.). Затухание берётся из `BlockInfo::light_filter`, непрозрачные
блоки свет не пропускают. Свет пока считается в пределах одного чанка, без
горизонтального сэмплирования соседних чанков.

## Полный список MCPE пакетов 113

Направление указано как типичное для PM 1.6.2 / 1.1.5. Статус реализации относится к текущему коду PureLegacy.

> Таблица ниже — исторический срез. Многие пакеты уже имеют builder/parser в
> `crates/protocol`, но ещё не включены в gameplay-flow. Актуальное состояние и
> порядок работ: [`gameplay-roadmap.md`](gameplay-roadmap.md).

| Hex | ID | Имя | Обычное направление | Статус в PureLegacy |
|---:|---:|---|---|---|
| 0x01 | 1 | LoginPacket | C->S | Реализован: parse login/JWT payload, проверка protocol |
| 0x02 | 2 | PlayStatusPacket | S->C | Реализован: builder |
| 0x03 | 3 | ServerToClientHandshakePacket | S->C | Реализован codec; отправляется при `encryption=true` (config-gated best-effort) |
| 0x04 | 4 | ClientToServerHandshakePacket | C->S | Принимается; при pending encryption включает AES-256-CFB8 сессию и продолжает login |
| 0x05 | 5 | DisconnectPacket | Both | Реализован: builder S->C |
| 0x06 | 6 | ResourcePacksInfoPacket | S->C | Реализован: builder (пустой список) |
| 0x07 | 7 | ResourcePackStackPacket | S->C | Реализован: builder (пустой стек) |
| 0x08 | 8 | ResourcePackClientResponsePacket | C->S | Реализован: parse status/packIds |
| 0x09 | 9 | TextPacket | Both | Частично: parse входящий type 0/1, build raw/chat |
| 0x0a | 10 | SetTimePacket | S->C | Реализован: builder + `/time` (broadcast) |
| 0x0b | 11 | StartGamePacket | S->C | Реализован: builder (фиксированные поля 113) |
| 0x0c | 12 | AddPlayerPacket | S->C | Builder есть; в текущем flow не отправляется |
| 0x0d | 13 | AddEntityPacket | S->C | Builder есть; для мобов (E6) |
| 0x0e | 14 | RemoveEntityPacket | S->C | Реализован: despawn/выход из view |
| 0x0f | 15 | AddItemEntityPacket | S->C | Реализован: dropped items |
| 0x10 | 16 | AddHangingEntityPacket | S->C | Builder есть |
| 0x11 | 17 | TakeItemEntityPacket | S->C | Реализован: pickup |
| 0x12 | 18 | MoveEntityPacket | S->C | Реализован: item movement (10 Hz) |
| 0x13 | 19 | MovePlayerPacket | Both | Частично: parse C->S, builder S->C |
| 0x14 | 20 | RiderJumpPacket | C->S | Не реализован |
| 0x15 | 21 | RemoveBlockPacket | C->S | Не реализован |
| 0x16 | 22 | UpdateBlockPacket | S->C | Не реализован |
| 0x17 | 23 | AddPaintingPacket | S->C | Builder есть |
| 0x18 | 24 | ExplodePacket | S->C | Builder есть |
| 0x19 | 25 | LevelSoundEventPacket | Both | Не реализован |
| 0x1a | 26 | LevelEventPacket | S->C | Не реализован |
| 0x1b | 27 | BlockEventPacket | S->C | Builder есть |
| 0x1c | 28 | EntityEventPacket | Both | Реализован: hurt/death/respawn |
| 0x1d | 29 | MobEffectPacket | S->C | Builder есть |
| 0x1e | 30 | UpdateAttributesPacket | S->C | Не реализован |
| 0x1f | 31 | MobEquipmentPacket | Both | Не реализован |
| 0x20 | 32 | MobArmorEquipmentPacket | Both | Не реализован |
| 0x21 | 33 | InteractPacket | C->S | Частично: parse |
| 0x22 | 34 | BlockPickRequestPacket | C->S | Не реализован |
| 0x23 | 35 | UseItemPacket | C->S | Реализован: place block |
| 0x24 | 36 | PlayerActionPacket | C->S | Реализован: break/respawn |
| 0x25 | 37 | EntityFallPacket | C->S | Не реализован |
| 0x26 | 38 | HurtArmorPacket | S->C | Builder есть |
| 0x27 | 39 | SetEntityDataPacket | S->C | Builder есть |
| 0x28 | 40 | SetEntityMotionPacket | S->C | Builder есть |
| 0x29 | 41 | SetEntityLinkPacket | S->C | Builder есть |
| 0x2a | 42 | SetHealthPacket | S->C | Реализован: health/death/respawn |
| 0x2b | 43 | SetSpawnPositionPacket | S->C | Реализован: builder |
| 0x2c | 44 | AnimatePacket | Both | Реализован: relay |
| 0x2d | 45 | RespawnPacket | Both | Реализован: respawn flow |
| 0x2e | 46 | DropItemPacket | C->S | Реализован: item entity |
| 0x2f | 47 | InventoryActionPacket | Both (legacy S->C) | Builder + parse |
| 0x30 | 48 | ContainerOpenPacket | S->C | Не реализован |
| 0x31 | 49 | ContainerClosePacket | Both | Не реализован |
| 0x32 | 50 | ContainerSetSlotPacket | Both | Не реализован |
| 0x33 | 51 | ContainerSetDataPacket | S->C | Builder есть |
| 0x34 | 52 | ContainerSetContentPacket | Both | Не реализован |
| 0x35 | 53 | CraftingDataPacket | S->C | Builder есть (пустой список `crafting_data` + полный layout `crafting_data_full`, все 6 типов рецептов) + parse |
| 0x36 | 54 | CraftingEventPacket | C->S | Не реализован |
| 0x37 | 55 | AdventureSettingsPacket | Both | Реализован: builder S->C |
| 0x38 | 56 | BlockEntityDataPacket | Both | Не реализован |
| 0x39 | 57 | PlayerInputPacket | C->S | Не реализован |
| 0x3a | 58 | FullChunkDataPacket | S->C | Реализован: builder + flat chunk generator |
| 0x3b | 59 | SetCommandsEnabledPacket | S->C | Реализован: builder |
| 0x3c | 60 | SetDifficultyPacket | Both | Реализован: builder S->C + `/difficulty` |
| 0x3d | 61 | ChangeDimensionPacket | S->C | Builder есть |
| 0x3e | 62 | SetPlayerGameTypePacket | Both | Не реализован |
| 0x3f | 63 | PlayerListPacket | S->C | Реализован: ADD builder |
| 0x40 | 64 | SimpleEventPacket | S->C | Builder + parse |
| 0x41 | 65 | EventPacket | Both | Builder + parse |
| 0x42 | 66 | SpawnExperienceOrbPacket | Both | Builder + parse |
| 0x43 | 67 | ClientboundMapItemDataPacket | S->C | Builder есть (упрощённый + полный layout) |
| 0x44 | 68 | MapInfoRequestPacket | C->S | Не реализован |
| 0x45 | 69 | RequestChunkRadiusPacket | C->S | Реализован: parse |
| 0x46 | 70 | ChunkRadiusUpdatedPacket | S->C | Реализован: builder |
| 0x47 | 71 | ItemFrameDropItemPacket | C->S | Не реализован |
| 0x48 | 72 | ReplaceItemInSlotPacket | S->C | Builder есть |
| 0x49 | 73 | GameRulesChangedPacket | S->C | Builder есть |
| 0x4a | 74 | CameraPacket | S->C | Не реализован |
| 0x4b | 75 | AddItemPacket | S->C | Builder есть |
| 0x4c | 76 | BossEventPacket | Both | Builder + parse |
| 0x4d | 77 | ShowCreditsPacket | Both | Реализован: builder/parser + `/credits` |
| 0x4e | 78 | AvailableCommandsPacket | S->C | Не реализован |
| 0x4f | 79 | CommandStepPacket | C->S | Не реализован |
| 0x50 | 80 | CommandBlockUpdatePacket | C->S | Не реализован |
| 0x51 | 81 | UpdateTradePacket | S->C | Builder есть |
| 0x52 | 82 | UpdateEquipPacket | S->C | Builder есть |
| 0x53 | 83 | ResourcePackDataInfoPacket | S->C | Builder есть |
| 0x54 | 84 | ResourcePackChunkDataPacket | S->C | Не реализован |
| 0x55 | 85 | ResourcePackChunkRequestPacket | C->S | Не реализован |
| 0x56 | 86 | TransferPacket | S->C | Реализован: builder + `/transfer` |
| 0x57 | 87 | PlaySoundPacket | S->C | Реализован: builder + `/playsound` |
| 0x58 | 88 | StopSoundPacket | S->C | Реализован: builder + `/stopsound` |
| 0x59 | 89 | SetTitlePacket | S->C | Реализован: builder + `/title` |
| 0x5a | 90 | AddBehaviorTreePacket | S->C | Builder есть |
| 0x5b | 91 | StructureBlockUpdatePacket | C->S | Не реализован |
| 0x5c | 92 | ShowStoreOfferPacket | S->C | Реализован: builder (offer id + redirect type) |
| 0x5d | 93 | PurchaseReceiptPacket | C->S | Не реализован |
| 0xfe | 254 | BatchPacket (outer) | Both | Реализован: zlib encode/decode, raw fallback |

## Примечания по реализации PureLegacy

- **Безопасность/легитимность**: код предназначен для собственного локального ядра. Нет логики подмены/спуфинга пакетов для обхода античита или EULA чужих серверов.
- **Login**: парсится минимум login wrapper и JWT payload; проверяется только `protocol == 113`. Подпись Mojang/JWT не проверяется. Encryption (`ServerToClientHandshake`/`ClientToServerHandshake`, AES-256-CFB8) реализован как config-gated best-effort (`encryption=true`, по умолчанию `false`); без валидного client identity public key сервер продолжает login без шифрования.
- **StartGame**: поля соответствуют PM 1.6.2 порядку для 113 (`entityUniqueId`, `runtimeId`, `gamemode`, `pos`, `pitch/yaw`, `seed=-1`, `dimension=0`, `generator=1`, `worldGamemode`, `difficulty`, `spawn`, `achievementsDisabled`, `dayCycleStopTime=-1`, `edu`, `rain/lightning`, `commandsEnabled`, `isTexturePacksRequired`, `gameRules count`, `levelId`, `worldName`, `premiumWorldTemplateId`, `unknownBool`, `currentTick i64 LE`).
- **MovePlayer**: wire layout 113 — runtimeId, pos, pitch, yaw, bodyYaw, mode, onGround, ridingEid, optional teleport int1/int2.
- **MoveEntity**: wire layout 113 — runtimeId, pos, pitch byte, headYaw byte, yaw byte, onGround bool, teleported bool (без flags-байта; порядок pitch/headYaw/yaw как в PM 1.6.2).
- **PlayerList ADD**: `type=0`, count, `[uuid 16 wire][varlong uniqueId][string name][string skinId][blob skin]`.
- **Chunk**: сериализация совместима с PM 1.6.2 `Chunk::networkSerialize()`/`SubChunk::networkSerialize()` для простого плоского мира.
- **Реализовано в gameplay-flow**: вход/спавн, chunk streaming, движение, teleport/respawn, ломание/установка блоков, inventory/hotbar sync, entity core + dropped items (дроп/физика/подбор/despawn), команды, permissions, query/RCON, сохранение мира и игроков.
- **Ещё не реализовано**: мобы/AI, combat с мобами и бронёй, голод/регенерация, крафт, block entities, шифрование, авторизация Xbox Live. План — в [`gameplay-roadmap.md`](gameplay-roadmap.md).
