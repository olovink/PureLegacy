# Lua-плагины

Сервер загружает Lua-плагины из каталога `plugins/` (настраивается через
`plugins.directory` в `pure.yml` или `plugins-directory` в `server.properties`).
Каждый плагин выполняется в отдельном состоянии Lua 5.4.

Загружайте только доверенные скрипты: плагин получает полный стандартный Lua и
доступ к host API сервера.

## Формат плагина

Файл `.lua` должен вернуть таблицу. Поля `name`, `version` и `description`
необязательны.

```lua
local plugin = {
  name = "example",
  version = "1.0.0",
  description = "Example plugin"
}

function plugin.on_load(server)
  server.logger.info("loading")
end

function plugin.on_enable(server)
  -- Вызывается после загрузки всех плагинов.
end

function plugin.on_disable(server)
  -- Вызывается при остановке сервера.
end

function plugin.on_tick(server)
  -- Вызывается каждый тик, пока плагин включён.
end

function plugin.on_player_join(server, player)
  server.broadcast_chat("[+] " .. player.name)
end

function plugin.on_player_quit(server, player)
  server.broadcast_chat("[-] " .. player.name .. " (" .. (player.reason or "quit") .. ")")
end

function plugin.on_player_chat(server, event)
  -- event: { name, display_name, message }
  -- вернуть false, чтобы отменить сообщение
  if event.message == "secret" then
    server.send_message(event.name, "This message is blocked.")
    return false
  end
end

function plugin.on_enable(server)
  server.register_command("ping", "Replies with pong", "any", function(server, ctx)
    ctx.reply("pong " .. table.concat(ctx.args, " "))
  end)
end

return plugin
```

## Lifecycle и события

- `on_load(server)` — сразу после выполнения файла.
- `on_enable(server)` — после загрузки всех плагинов.
- `on_disable(server)` — при остановке сервера (в обратном порядке загрузки).
- `on_tick(server)` — каждый тик, пока плагин включён.
- `on_player_join(server, player)` — игрок вошёл в игру.
- `on_player_quit(server, player)` — игрок вышел (`player.reason` содержит причину).
- `on_player_chat(server, event)` — чат игрока; `return false` отменяет отправку.
- `on_player_death(server, player)` — игрок умер.
- `on_player_respawn(server, player)` — игрок возродился.
- `on_block_break(server, event)` — игрок ломает блок; `return false` отменяет ломание.
- `on_block_place(server, event)` — игрок ставит блок; `return false` отменяет установку.

Ошибка в `on_tick`/событии отключает плагин. Ошибка в `on_load`/`on_enable` не
даёт плагину включиться.


`on_block_break` / `on_block_place` получают `event`:

- `name`, `display_name`
- `player` — снимок игрока
- `x`, `y`, `z` — координаты блока
- `block_id`, `block_meta`
- `face` (для place; для break сейчас `0`)
## Server API

Планировщик задач (выполняются в главном потоке сервера):

- `server.set_timeout(ticks, fn)` — выполнить один раз через N тиков, возвращает id.
- `server.set_interval(ticks, fn)` — выполнять каждые N тиков, возвращает id.
- `server.cancel_task(id)` — отменить задачу.

Пример:

```lua
function plugin.on_enable(server)
  server.set_interval(20 * 30, function(s)
    s.broadcast_chat("Онлайн: " .. s.online_players())
  end)
end
```

Метрики:

- `server.online_players()` / `server.get_online()`
- `server.max_players()` / `server.get_max_players()`
- `server.tps()` / `server.get_tps()`
- `server.mspt()` / `server.get_mspt()`
- `server.tick()` / `server.get_tick()`
- `server.avg_ping_ms()`

Игроки:

- `server.get_players()` — массив игроков.
- `server.get_player(name)` — игрок или `nil` (без учёта регистра).

Поля игрока: `name`, `display_name`, `x`, `y`, `z`, `yaw`, `pitch`, `health`,
`gamemode`, `ping`.

Сообщения и действия:

- `server.broadcast_chat(text)`
- `server.broadcast_tip(text)`
- `server.broadcast_popup(text)`
- `server.send_message(player_name, text)`
- `server.kick(player_name, reason?)`
- `server.run_command(command)` — выполнить команду от имени консоли.
- `server.register_command(name, description, permission, fn)` — зарегистрировать команду плагина.

Команды плагинов:

- имя команды сохраняется в нижний регистр, duplicates игнорируются;
- `permission` может быть `"any"` или строкой права (например, `"myplugin.admin"`);
- обработчик получает `(server, ctx)`, где `ctx` содержит `name`, `display_name`,
  `args` (массив), `is_console`, `plugin` и `reply(text)`;
- `ctx.reply(text)` отправляет ответ инициатору команды;
- возвращённая строка тоже становится ответом, `true` запрашивает остановку сервера.

Команды плагинов видны в `/help` и в автодополнении клиента (для игроков с правом).

Логи:

- `server.logger.info(msg)` / `warn` / `error` / `debug`
- `server.log_info(msg)` / `log_warn` / `log_error` / `log_debug`
- `server.log(level, msg)` (`0=error, 1=warn, 2=debug, 3=info`)

Также доступен глобальный алиас `host` (для совместимости со старыми скриптами).

## Команда

`/plugins` (алиас `/pl`) показывает загруженные плагины, версии и статус.

