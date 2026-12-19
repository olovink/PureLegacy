# Lua-плагины

Сервер загружает Lua-плагины из каталога `plugins/` (настраивается через
`plugins.directory` в `pure.yml` или `plugins-directory` в `server.properties`).
Каждый плагин выполняется в отдельном состоянии Lua 5.4.

Загружайте только доверенные скрипты: плагин получает полный стандартный Lua и
доступ к host API сервера.

## Формат плагина

Файл `.lua` должен вернуть таблицу. Поля `name` и `version` необязательны.

```lua
local plugin = { name = "example", version = "0.1.0" }

function plugin.on_load(host)
    host.log(3, "loading")
end

function plugin.on_enable(host)
    -- Вызывается после загрузки всех плагинов.
end

function plugin.on_tick(host)
    -- Вызывается каждый тик для включённого плагина.
end

function plugin.on_disable(host)
    -- Вызывается при остановке сервера.
end

return plugin
```

Lifecycle:

- `on_load(host)` — сразу после выполнения файла.
- `on_enable(host)` — после загрузки всех плагинов.
- `on_tick(host)` — каждый тик, пока плагин включён.
- `on_disable(host)` — при остановке сервера, в обратном порядке загрузки.

Возврат `false` или строки с ошибкой из `on_load`/`on_enable` считается ошибкой.
Ошибка в `on_tick` отключает плагин.

## Host API

```lua
host.log(level, message)   -- 0 error, 1 warn, 2 debug, остальное info
host.online_players()      -- number
host.max_players()         -- number
host.avg_ping_ms()         -- number
host.tps()                 -- number
host.mspt()                -- number
host.tick()                -- number
host.broadcast_tip(text)    -- hotbar tip
host.broadcast_popup(text)  -- popup
host.broadcast_chat(text)   -- chat/system message
```

Метрики обновляются каждый тик. Сообщения, отправленные во время тика,
рассылаются после его завершения.

## Пример

```lua
local plugin = { name = "tick_chat", version = "0.1.0" }

function plugin.on_tick(host)
    if host.tick() % 600 == 0 then
        host.broadcast_chat(("TPS: %.1f, MSPT: %.1f"):format(host.tps(), host.mspt()))
    end
end

return plugin
```

## Команда

`/plugins` (алиас `/pl`) показывает загруженные плагины, их версии и статус.
