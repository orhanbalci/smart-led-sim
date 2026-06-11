# embedded-home-light

A Wokwi showcase project combining three `no_std` Rust crates for embedded home lighting.

[![CI](https://github.com/orhanbalci/embedded-home-light/actions/workflows/ci.yml/badge.svg)](https://github.com/orhanbalci/embedded-home-light/actions)

## Crates showcased

| Crate | What it does here |
|---|---|
| [`ferrocron`](https://crates.io/crates/ferrocron) | Schedules effect transitions via cron expressions — zero allocation, no `std::time` |
| [`smart-leds-fx`](https://crates.io/crates/smart-leds-fx) | Provides the Rainbow and Breathe lighting effect iterators |
| [`lib8tion`](https://crates.io/crates/lib8tion) | Fast 8-bit math: `ease8InOutSine` for the breathe curve, `scale8` for brightness |

## Hardware

An ESP32-C3 driving 16 × WS2812B LEDs (2×8 matrix) via the RMT peripheral on GPIO8.

```
ESP32-C3  GPIO8  ──►  WS2812B DIN
ESP32-C3  3V3    ──►  WS2812B VCC
ESP32-C3  GND    ──►  WS2812B GND
```

## Effects schedule

Three effects cycle automatically, triggered by `ferrocron` cron expressions:

| Cron expression  | Fires at              | Effect              |
|------------------|-----------------------|---------------------|
| `0 * * * * *`   | Top of every minute   | 🌈 Rainbow hue sweep |
| `30 * * * * *`  | 30s past every minute | 🌬️ Breathing white  |
| `0 0 22 * * *`  | 22:00 every day       | 🕯️ Warm dim night   |

The simulated clock starts at **21:59:45** so you can see the warm-dim
transition fire within 15 seconds of boot.

## Run in Wokwi (browser)

> **[▶ Open in Wokwi](https://wokwi.com/projects/new/rust-nostd-esp32-rust-board)**
> *(after cloning, paste your project ID here)*

## Run locally with Wokwi VS Code extension

1. Install the [Wokwi for VS Code](https://marketplace.visualstudio.com/items?itemName=wokwi.wokwi-vscode) extension
2. Build the firmware:
   ```sh
   cargo build --release
   ```
3. Press `F1` → **Wokwi: Start Simulator**

## Build from source

```sh
# Install target
rustup target add riscv32imc-unknown-none-elf

# Build
cargo build --release
```

## Project structure

```
embedded-home-light/
├── src/
│   └── main.rs        # firmware — effect loop + cron scheduling
├── diagram.json       # Wokwi circuit diagram
├── wokwi.toml         # Wokwi simulator config
├── Cargo.toml
└── rust-toolchain.toml
```

## How it works

```
                  ┌─────────────────────────────────┐
                  │         ferrocron               │
                  │  CronExpr::parse("0 * * * * *") │
                  │  .next_after(now_dt)             │  ← zero alloc,
                  │  → fires effect transition       │    pure integer math
                  └──────────────┬──────────────────┘
                                 │ effect switch
                  ┌──────────────▼──────────────────┐
                  │       smart-leds-fx              │
                  │  RainbowIterator / custom effects │  ← iterator over RGB8
                  └──────────────┬──────────────────┘
                                 │ RGB8 pixel data
                  ┌──────────────▼──────────────────┐
                  │           lib8tion               │
                  │  ease8InOutSine(phase)            │  ← 8-bit math
                  │  scale8(brightness, level)        │    no floats, no FPU
                  └──────────────┬──────────────────┘
                                 │ final RGB8 values
                  ┌──────────────▼──────────────────┐
                  │      esp-hal-smartled            │
                  │  RMT → WS2812B protocol          │  ← hardware driver
                  └─────────────────────────────────┘
```

## License

MIT
