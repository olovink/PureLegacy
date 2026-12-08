# Reference data

Pinned copies of the protocol-113 reference resources used by
[`../gen_protocol_data.js`](../gen_protocol_data.js) to generate
`crates/server/src/server/player/vanilla_data.rs`.

Source: `examples/LiteCore-public` (PocketMine-форк для Bedrock 1.1.5),
`src/pocketmine/resources/`.

| File | Size | SHA-256 |
|---|---:|---|
| `creativeitems.json` | 72 275 | `9B0D51BA31315FD7441494FBD56EDA7E9310826494429F463EEB4C72564108CA` |
| `recipes.json` | 346 352 | `432AE007867C107C10945E0D7995FDC2CAFB35FFD911E58BABD92D04A73EB8EA` |

Regenerate with:

```powershell
node tools/gen_protocol_data.js
```

`examples/` is not tracked, so these copies are what keeps the generation
reproducible in a clean checkout.
