# UI check

The shipping window with stand-ins for sound, Discord, network and disk. Run from the project root.

```
cargo run --release --locked --manifest-path tools/ui-check/Cargo.toml -- --self-check          everything
... -- --self-check use                                                                          listening, favorites, menu, search, layout
... -- --self-check 0                                                                            one of eight motion combinations, 0 to 7
... -- favorites out.png 1280 780 blue ru full                                                   a picture
... -- icon discord-icon.png                                                                     the picture for Discord
```

Pages: home, search, library, favorites, account, settings, queue, playlist, menu. Scenes: empty, library, full. All names in the pictures are made up. The parts `use` and 0 to 7 are independent and may run at the same time.
