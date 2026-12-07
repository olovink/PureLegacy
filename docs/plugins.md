# Plugins

PureLegacy can load native plugins from the `plugins/` directory (configurable with `plugins.directory` in `pure.yml` or `plugins-directory` in `server.properties`).

## Plugin format

A plugin is a native dynamic library (`.dll` on Windows, `.so` on Linux, `.dylib` on macOS) that exports a C ABI symbol:

```c
const PureLegacyPluginApi* purelegacy_plugin(void);
```

The returned pointer must stay valid until the host calls `on_disable` and unloads the library.

### C ABI (version 1)

```c
typedef struct PureLegacyHostApi {
    uint32_t api_version;
    void (*log)(uint32_t level, const char* msg); // 1=error,2=warn,3=info,4=debug

    uint32_t (*get_online_players)(void* ctx);
    uint32_t (*get_max_players)(void* ctx);
    double   (*get_tps)(void* ctx);
    double   (*get_mspt)(void* ctx);
    double   (*get_avg_ping_ms)(void* ctx);

    void (*broadcast_tip)(void* ctx, const char* msg);
    void (*broadcast_popup)(void* ctx, const char* msg);
} PureLegacyHostApi;

typedef struct PureLegacyPluginInfo {
    uint32_t api_version;      // must be 1
    const char* name;          // required
    const char* version;       // required
    const char* description;   // optional, may be NULL
} PureLegacyPluginInfo;

typedef struct PureLegacyPluginApi {
    PureLegacyPluginInfo info;
    int32_t (*on_load)(const PureLegacyHostApi* host, void* ctx);   // 0 = success
    int32_t (*on_enable)(const PureLegacyHostApi* host, void* ctx); // 0 = success, optional
    void    (*on_disable)(const PureLegacyHostApi* host, void* ctx); // optional
    void    (*on_tick)(const PureLegacyHostApi* host, void* ctx);    // optional, called every server tick
} PureLegacyPluginApi;
```

`ctx` is an opaque host context pointer. Pass it back to host API functions.

### Lifecycle

1. Server scans `plugins/` for supported library files (sorted by file name).
2. For each library, server resolves `purelegacy_plugin` and validates `api_version`.
3. Calls `on_load(host, ctx)`.
4. After all plugins are loaded, calls `on_enable(host, ctx)` for each loaded plugin.
5. During gameplay, calls `on_tick(host, ctx)` every server tick for enabled plugins.
6. On server shutdown, calls `on_disable(host, ctx)` in reverse order and unloads libraries.

If `on_load`/`on_enable` returns a non-zero value, the plugin is treated as failed.
If `on_tick` panics (Rust plugins), the host disables that plugin.

## Included example: StatusTip

Source: `plugins_src/status_tip/`  
Built DLL (Windows): `plugins/purelegacy_status_tip.dll`

What it does:
- every 1 second broadcasts a tip (hotbar text) to all players;
- shows online players, ping (avg), TPS, and server load (MSPT / 50ms);
- uses right-side padding and top newlines for a scoreboard-like tipboard near the hotbar (tweak RIGHT_OFFSET_SPACES / TOP_LINES in source).

Build:

```powershell
cd plugins_src/status_tip
cargo build --release
```

Then copy the built library into `plugins/`.

The loader scans the directory for `.dll`/`.so`/`.dylib` files and does not
depend on the file name (entries are loaded in path order), so the library can be
renamed, e.g. `status_tip.dll`.

