# The models

What Green Wave shows from Blender is made here, and only Green Wave uses it.

| Kit | What it is | Built by |
| --- | --- | --- |
| [`road-vehicles`](road-vehicles.md) | cars, a van, a taxi, a lorry, a bus and people on bicycles | `road-vehicles.ts` |
| [`street-kit`](street-kit.md) | what stands in a street, trees, and the surfaces of houses, roads and lawns | `street-kit.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. Nobody needs Blender to build or play the game.

## Changing a model

[asset-tooling](https://github.com/moritzbrantner/asset-tooling) is the tool: a checkout beside this repository, with `bun install` done, Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/street-kit.ts
```

That builds in `target/kits/street-kit`, checks what the kit may cost, and writes `assets/kits/street-kit`. Commit the recipe and the models together. Files there are named by their contents, so a changed piece adds only itself. Do not commit pictures of the models.

`ASSET_TOOLING_BLENDER=<blender> bun test --timeout 120000 kits/test/<name>.test.ts` builds a kit and checks it. CI does not run it.

Both are put together by `atlas-kit.ts`. `railway_kit.py` and `railway_atlas.py` are copies from another game's kit, used here for their shapes and paint. The vehicles are adapted from two CC0 packs in asset-tooling's catalogue (`git lfs install --local`, then `git lfs pull` there).

`scripts/pack-kits.sh` packs the finished models into `target/` for the game.
