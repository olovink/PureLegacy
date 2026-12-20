# PureLegacy

**Ядро сервера Minecraft: Bedrock Edition 1.1.5 (протокол 113) на Rust.**

> Проект ориентирован на простую и быструю базу для классического Bedrock 1.1.5:
> сеть, генерация мира и базовый геймплей.
>
> Тип проекта: ядро / выделенный сервер (server core), платформы Windows, Linux и macOS.
> Минимальная поддерживаемая версия Rust (MSRV) — 1.88.

## Возможности

- **Сеть / протокол** — RakNet 6 + MCPE protocol 113, login / resource-pack
  flow, batch/packet handling, базовая синхронизация игроков.
- **Мир** — генерация в стиле Java 1.12.2, сохранение чанков в Bedrock LevelDB,
  фоновая загрузка/запись, streaming чанков с prefetch/backpressure,
  расчёт sky/block light.
- **Геймплей** — движение/телепорт/respawn, блоки и инвентарь, entity core +
  dropped items, здоровье/урон/смерть, команды, permissions, query, RCON.
- **Typed ECS** — compile-time ECS-плагины (`typed_ecs`) для внутренних систем сервера; runtime создаётся при старте и тикуется вместе с сервером.
- **Lua-плагины** — загрузка `.lua` из `plugins/`, lifecycle, события, планировщик и собственные команды
  (tick/join/quit/chat/death/respawn/block break/place), API для игроков, метрик,
  сообщений, команд и планировщика задач.

## Быстрый старт

```powershell
cargo build -p purelegacy-server
cargo run -p purelegacy-server
```

## Документация

- [Протокол 113](protocol-113.md) — устройство протокола, каталог всех пакетов,
  payload и кодеки.
- [Roadmap по геймплею](gameplay-roadmap.md) — состояние gameplay-слоя и порядок
  работ.
- [Lua-плагины](plugins.md) — формат плагина, lifecycle и host API.
- [Архитектурный аудит](architecture-audit.md) — находки по сети, workers и
  хранилищу.
- [Архитектурный обзор и план развития](architecture-review.md) — метрики,
  проблемы по уровням и план улучшений.

---

Исходный код: [github.com/olovink/PureLegacy](https://github.com/olovink/PureLegacy).
Лицензия — MIT.
