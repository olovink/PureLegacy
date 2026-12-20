# PureLegacy

[![CI](https://github.com/olovink/PureLegacy/actions/workflows/ci.yml/badge.svg)](https://github.com/olovink/PureLegacy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
![Minecraft: Bedrock Edition 1.1.5](https://img.shields.io/badge/Minecraft-Bedrock%201.1.5-62B47A?logo=minecraft&logoColor=white)
![Protocol 113](https://img.shields.io/badge/protocol-113-blue)
![Rust 1.88+](https://img.shields.io/badge/Rust-1.88%2B-orange?logo=rust&logoColor=white)

**Ядро сервера Minecraft: Bedrock Edition 1.1.5 (протокол 113) на Rust.** Лёгкая и быстрая база для классического Bedrock 1.1.5: сеть, генерация мира и базовый геймплей.

## Возможности

- **Сеть / протокол**
  - RakNet 6 + MCPE protocol 113
  - Login / resource-pack flow
  - Batch/packet handling, базовая синхронизация игроков
- **Мир**
  - Генерация мира в стиле Java 1.12.2 (биомы/шумы/декорации) с конвейером, совместимым с LiteCore-подходом
  - Сохранение чанков в Bedrock LevelDB (`0x2f`, `0x2d`, `0x76` v4, `0x36` FinalizedState)
  - Фоновая загрузка/запись мира (write-behind)
  - Стриминг чанков с prefetch/backpressure/dirty-resend
  - Расчёт sky/block light и передача light-данных в chunk payload
- **Геймплей (база)**
  - Движение/телепорт/respawn с authoritative-проверками
  - Блоки, инвентарь/хотбар, базовые взаимодействия
  - Entity core + dropped item entities (спавн/подбор/merge/despawn)
  - Здоровье/урон/смерть (падение/лава/void), death/respawn flow
  - Команды, permissions/op, gamemode, query, RCON
- **Администрирование**
  - `/op`, `/deop`, `/perm`, `/ban`, `/pardon`, `/ban-ip`, `/pardon-ip`, `/banlist`, `/whitelist`
  - Профилирование: `PURELEGACY_PROFILE=1` и команда `/profiler`
- **Typed ECS** — compile-time ECS-плагины (`typed_ecs`) в ядре сервера
- **Lua-плагины**
  - Загрузка `.lua` плагинов из `plugins/`
  - Lifecycle и события: `on_load` / `on_enable` / `on_disable` / `on_tick`, join/quit/chat/death/respawn, block break/place (cancelable)
  - API: игроки, метрики, сообщения, kick, команды, собственные команды плагинов, планировщик задач, логи

## Быстрый старт

### Требования

- Rust 1.88+ (MSRV, указан в `rust-version` в `Cargo.toml`)
- Windows/Linux/macOS

MSRV проверяется через [`cargo-msrv`](https://github.com/foresterre/cargo-msrv): `cargo msrv verify`.

### Сборка и запуск

```powershell
cargo build -p purelegacy-server
cargo run -p purelegacy-server
```

Быстрый release-профиль (без LTO):

```powershell
cargo build --profile release-fast -p purelegacy-server
```

## Конфигурация

Сервер использует `server.properties` и/или `pure.yml` (в зависимости от настроек/параметров).  
Логи пишутся в `logs/latest.log` (ротация в `logs/<дата-время>.log.gz`).

Язык сообщений: `language=auto` (по умолчанию) определяет язык по локали ОС
(сейчас поддерживаются `en` и `ru`), либо задайте явно `language=en`/`language=ru`
(`lang` также принимается) в `server.properties`/`pure.yml`; неизвестные ключи
сообщений падают обратно на английский.

Шифрование трафика: `encryption=true` в `server.properties`/`pure.yml`
(по умолчанию выключено). Используется ECDH P-384 + HKDF-SHA256 + AES-256-CFB8
после `ServerToClientHandshake`.

Полезные параметры логирования:
- `--log-level debug`
- `--no-log-color`
- `--log-file-path logs/server.log`

Переменная окружения `RUST_LOG` также поддерживается.

## Плагины (Lua)

Сервер загружает `.lua` плагины из `plugins/` (настраивается через `plugins.directory` / `plugins-directory`).
Каждый плагин работает в отдельном состоянии Lua 5.4.

```lua
local plugin = { name = "hello", version = "1.0.0" }

function plugin.on_player_join(server, player)
    server.broadcast_chat("Добро пожаловать, " .. player.name .. "!")
end

function plugin.on_tick(server)
    if server.tick() % 600 == 0 then
        server.broadcast_tip("Онлайн: " .. server.online_players())
    end
end

return plugin
```

API: lifecycle (`on_load`/`on_enable`/`on_disable`/`on_tick`), события игрока
(join/quit/chat), метрики сервера, рассылка/сообщения, kick и выполнение команд.
Подробнее: [`docs/plugins.md`](docs/plugins.md).

## Структура проекта

```text
crates/
  protocol/   # MCPE protocol 113 (packets/types/reader/writer)
  raknet/     # RakNet implementation
  server/     # Сервер, мир, геймплей, команды, плагины
docs/         # Документация по протоколу и геймплею
plugins/      # Lua-плагины
```

## Документация

Онлайн-версия: <https://olovink.github.io/PureLegacy/>

- [`docs/protocol-113.md`](docs/protocol-113.md) — протокол 113: каталог всех пакетов, payload и кодеки
- [`docs/gameplay-roadmap.md`](docs/gameplay-roadmap.md) — roadmap по геймплею
- [`docs/plugins.md`](docs/plugins.md) — Lua-плагины: lifecycle и host API
- [`docs/architecture-audit.md`](docs/architecture-audit.md) — архитектурный аудит
- [`docs/architecture-review.md`](docs/architecture-review.md) — обзор проблем и план развития

## Тесты

```powershell
cargo test --workspace
```

## Статус

Проект находится в активной разработке. API/поведение и часть протокольных деталей могут меняться.

## Лицензия

MIT — см. [`LICENSE`](LICENSE).
