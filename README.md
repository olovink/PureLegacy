# PureLegacy

Сервер **Minecraft Bedrock 1.1.5** (протокол **113**) на Rust.

## Что реализовано

- RakNet 6, MCPE 113, login/resource-pack flow, спавн игрока.
- Java 1.12.2-like worldgen: биомы protocol 113, пещеры, руды, деревья,
  decoration и структуры; LiteCore-подобный chunk pipeline с population.
- Асинхронная генерация/population/сборка чанков и write-behind сохранение.
- Bedrock LevelDB (`0x2f`, `0x2d`, `0x76` v4, `0x36` FinalizedState) и
  сохранение игроков.
- Chunk streaming с prefetch, backpressure и dirty-resend; базовый sky/block
  light в network payload.
- Движение, teleport/respawn через единый authoritative-путь, ломание и
  установка блоков, прочность инструментов, inventory/hotbar sync.
- Entity core и dropped item entities: дроп из инвентаря/блоков, гравитация,
  коллизия, merge неотправленных стаков, авто-подбор,
  `TakeItemEntity`/`RemoveEntity`, despawn по таймеру.
- Health/damage/death: fall/lava/void урон, `SetHealth`, hurt/death `EntityEvent`,
  блокировка действий после смерти, дроп инвентаря и respawn на spawn-точке.
- Команды, permissions/op, gamemode, чат/консоль, query, RCON.
- Файловые списки администратора: `/op`, `/deop`, `/perm`, `/ban`, `/pardon`,
  `/ban-ip`, `/pardon-ip`, `/banlist`, `/whitelist` (проверка при входе).
- Профилирование: `PURELEGACY_PROFILE=1` и команда `/profiler`.

## Логирование

Логи пишутся в `logs/latest.log`; предыдущий файл при старте с непустым
журналом сжимается в `logs/<дата-время>.log.gz`. Уровень по умолчанию — `info`;
переменная `RUST_LOG` имеет приоритет над `log-level`. Вывод на консоль и в файл,
цвет, timestamp, target и информацию о потоках можно настраивать ключами
`log-console`, `log-file`, `log-file-path`, `log-color`, `log-timestamp`,
`log-target`, `log-threads` и `log-thread-ids` в `server.properties`.
Те же основные параметры доступны через CLI, например
`--log-level debug --no-log-color --log-file-path logs/server.log`.

События `tracing` проходят через ограниченную очередь и записываются отдельным
потоком; при переполнении logger сообщает количество потерянных записей.
Ответы локальных команд отображаются независимо от фильтра уровня логирования.

## Сборка

```powershell
cargo build -p purelegacy-server
cargo run -p purelegacy-server
```

Быстрая сборка для тестов/итераций:

```powershell
cargo build --profile release-fast -p purelegacy-server
```

## Проверка

```powershell
cargo test --workspace
```

## Документация

- [`docs/protocol-113.md`](docs/protocol-113.md) — формат протокола 113 и
  текущие особенности реализации.
- [`docs/gameplay-roadmap.md`](docs/gameplay-roadmap.md) — состояние
  gameplay-слоя и план по сущностям, item entities, combat, инвентарю и мобам.
- [`docs/plugins.md`](docs/plugins.md) - native plugin loading (C ABI).
