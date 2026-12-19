<p align="center">
  <img src="theme/favicon.svg" width="80" height="80" alt="PureLegacy">
</p>

<h1 align="center">PureLegacy</h1>

<p align="center">
  <strong>Ядро сервера Minecraft: Bedrock Edition 1.1.5 (протокол 113) на Rust.</strong>
</p>

<p align="center">
  <a href="https://github.com/olovink/PureLegacy/actions/workflows/ci.yml"><img src="https://github.com/olovink/PureLegacy/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/Minecraft-Bedrock%201.1.5-62B47A?logo=minecraft&logoColor=white" alt="Minecraft: Bedrock Edition 1.1.5">
  <img src="https://img.shields.io/badge/protocol-113-blue" alt="Protocol 113">
  <img src="https://img.shields.io/badge/Rust-1.88%2B-orange?logo=rust&logoColor=white" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey" alt="Windows, Linux, macOS">
</p>

Лёгкий сервер **Minecraft: Bedrock Edition 1.1.5** (протокол **113**) на Rust.

> Проект ориентирован на простую и быструю базу для классического Bedrock 1.1.5: сеть, генерация мира, базовый геймплей и нативные плагины.

## О проекте

| | |
|---|---|
| **Игра** | Minecraft: Bedrock Edition **1.1.5** |
| **Протокол** | **113** (RakNet 6 + MCPE) |
| **Тип** | Ядро / выделенный сервер (server core) |
| **Язык** | Rust, MSRV **1.88** |
| **Платформы** | Windows, Linux, macOS |
| **Плагины** | Нативные `.dll` / `.so` / `.dylib` через C ABI |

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
- **Плагины**
  - Нативная загрузка плагинов (`.dll`/`.so`/`.dylib`) через C ABI
  - Lifecycle: `on_load` / `on_enable` / `on_disable` / `on_tick`
  - Host API: логирование, онлайн/TPS/MSPT/пинг, broadcast tip/popup

## Быстрый старт

### Требования

- Rust 1.88+ (MSRV; указан в `rust-version` в `Cargo.toml`)
- Windows/Linux/macOS

MSRV можно проверить с помощью [cargo-msrv](https://github.com/foresterre/cargo-msrv):

```powershell
cargo install cargo-msrv --locked
cargo msrv verify
```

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

## Плагины

Папка по умолчанию: `plugins/` (настраивается через `plugins.directory` / `plugins-directory`).

Документация по ABI и lifecycle: [`docs/plugins.md`](docs/plugins.md)

### Пример: StatusTip

В репозитории есть пример плагина-скорборда в виде tipboard (hotbar tip):
- исходники: `plugins_src/status_tip/`
- собранный Windows DLL: `plugins/purelegacy_status_tip.dll`

Что показывает:
- онлайн / максимум
- средний пинг
- TPS
- нагрузку сервера (MSPT / 50ms)

Сборка примера:

```powershell
cd plugins_src/status_tip
cargo build --release
```

После сборки скопируйте библиотеку в `plugins/`.

## Структура проекта

```text
crates/
  protocol/   # MCPE protocol 113 (packets/types/reader/writer)
  raknet/     # RakNet implementation
  server/     # Сервер, мир, геймплей, команды, плагины
docs/         # Документация по протоколу/геймплею/плагинам
plugins_src/  # Исходники плагинов (пример StatusTip)
plugins/      # Плагины для загрузки сервером
```

## Документация

Онлайн-версия: <https://olovink.github.io/PureLegacy/>

- [`docs/protocol-113.md`](docs/protocol-113.md) — протокол 113: каталог всех пакетов, payload и кодеки
- [`docs/gameplay-roadmap.md`](docs/gameplay-roadmap.md) — roadmap по геймплею
- [`docs/plugins.md`](docs/plugins.md) — нативные плагины (C ABI)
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
