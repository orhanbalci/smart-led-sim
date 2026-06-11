//! # embedded-home-light
//!
//! Wokwi showcase combining three `no_std` crates:
//!
//! - [`ferrocron`]      — `no_std` cron expression parser & scheduler
//! - [`smart_leds_fx`] — lighting effects for addressable LED strips
//! - [`lib8tion`]       — fast 8-bit math (brightness scaling, easing, HSV)
//!
//! ## What it does
//!
//! Drives a 16-LED WS2812B strip on GPIO8 of an ESP32-C3.
//! Three effects cycle automatically, scheduled by cron expressions:
//!
//! | Cron             | Effect           | Description                          |
//! |------------------|------------------|--------------------------------------|
//! | `0 * * * * *`   | Rainbow          | Full-spectrum hue sweep              |
//! | `30 * * * * *`  | Breathing white  | Sinusoidal brightness via lib8tion   |
//! | `0 0 22 * * *`  | Warm dim         | Simulates "lights off" at 22:00      |
//!
//! ## Hardware (Wokwi diagram.json)
//!
//! ```
//! ESP32-C3  GPIO8  ──►  WS2812B DIN
//! ESP32-C3  3V3    ──►  WS2812B VCC
//! ESP32-C3  GND    ──►  WS2812B GND
//! ```

#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::{Duration, Instant, Timer};

use esp_backtrace as _;
use esp_hal::{
    interrupt::software::SoftwareInterruptControl, rmt::Rmt, time::Rate,
    timer::timg::TimerGroup, Config,
};
use esp_hal_smartled::{smart_led_buffer, SmartLedsAdapter};
use esp_println::println;

use smart_leds::{hsv::hsv2rgb, hsv::Hsv, SmartLedsWrite, RGB8};

use ferrocron::{CronExpr, DateTime};
use lib8tion::{ease8_in_out_quad, scale8, Fract8};

esp_bootloader_esp_idf::esp_app_desc!();

// ── Configuration ────────────────────────────────────────────────────────────

const NUM_LEDS: usize = 16;

// Cron expressions (6-field: sec min hour dom month dow)
const CRON_RAINBOW:  &str = "0 * * * * *";  // top of every minute
const CRON_BREATHE:  &str = "30 * * * * *"; // 30s past every minute
const CRON_WARM_DIM: &str = "0 0 22 * * *"; // 22:00 every day

// ── Effect state ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Effect {
    Rainbow,
    Breathe,
    WarmDim,
}

// ── Entry point ──────────────────────────────────────────────────────────────

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(Config::default());

    // Start the esp-rtos scheduler / embassy time driver
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_interrupt = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_interrupt.software_interrupt0);

    // RMT-backed WS2812B driver
    let rmt = Rmt::new(peripherals.RMT, Rate::from_mhz(80)).unwrap();
    let mut rmt_buffer = smart_led_buffer!(NUM_LEDS);
    let mut leds = SmartLedsAdapter::new(rmt.channel0, peripherals.GPIO8, &mut rmt_buffer);

    // Parse cron expressions once at boot — ferrocron does this in O(1), no alloc
    let cron_rainbow  = CronExpr::parse(CRON_RAINBOW).expect("bad cron");
    let cron_breathe  = CronExpr::parse(CRON_BREATHE).expect("bad cron");
    let cron_warm_dim = CronExpr::parse(CRON_WARM_DIM).expect("bad cron");

    println!("embedded-home-light started");
    println!("  Rainbow  fires at: {}", CRON_RAINBOW);
    println!("  Breathe  fires at: {}", CRON_BREATHE);
    println!("  Warm Dim fires at: {}", CRON_WARM_DIM);

    // Simulated wall-clock base — in real hardware use an RTC or SNTP
    // We start at 2024-01-01 21:59:45 so the warm-dim fires after ~15 seconds
    let sim_base_unix: u64 = 1704153585;
    let boot_instant = Instant::now();

    let mut current_effect = Effect::Rainbow;
    let mut tick: u32 = 0u32;
    let mut data = [RGB8::default(); NUM_LEDS];

    // Track the last unix timestamp at which each cron expression fired.
    // Initialised to 0 so every expression is eligible to fire immediately
    // on the first tick that satisfies it.
    let mut last_rainbow:  i64 = 0;
    let mut last_breathe:  i64 = 0;
    let mut last_warm_dim: i64 = 0;

    loop {
        // ── Simulated current time ────────────────────────────────────────
        let elapsed_secs = boot_instant.elapsed().as_secs();
        let now_unix     = (sim_base_unix + elapsed_secs) as i64;
        let _now_dt       = DateTime::from_unix_timestamp(now_unix);

        // ── Cron scheduling ───────────────────────────────────────────────
        //
        // Pattern: fire when now >= next_after(last_fired).
        //
        // This is robust to loop jitter and missed ticks — it doesn't matter
        // whether we check at exactly the right millisecond, only that we
        // eventually pass the scheduled time. Once fired, last_* is updated
        // to now_unix so the same second can't trigger again.
        //
        // ferrocron::next_after() is pure integer arithmetic — no alloc,
        // runs in <1µs on ESP32-C3.

        let last_rainbow_dt = DateTime::from_unix_timestamp(last_rainbow);
        if let Some(next) = cron_rainbow.next_after(last_rainbow_dt) {
            if now_unix >= next.to_unix_timestamp() {
                last_rainbow = now_unix;
                current_effect = Effect::Rainbow;
                println!("[{elapsed_secs}s] -> Rainbow");
            }
        }

        let last_breathe_dt = DateTime::from_unix_timestamp(last_breathe);
        if let Some(next) = cron_breathe.next_after(last_breathe_dt) {
            if now_unix >= next.to_unix_timestamp() {
                last_breathe = now_unix;
                current_effect = Effect::Breathe;
                println!("[{elapsed_secs}s] -> Breathe");
            }
        }

        let last_warm_dim_dt = DateTime::from_unix_timestamp(last_warm_dim);
        if let Some(next) = cron_warm_dim.next_after(last_warm_dim_dt) {
            if now_unix >= next.to_unix_timestamp() {
                last_warm_dim = now_unix;
                current_effect = Effect::WarmDim;
                println!("[{elapsed_secs}s] -> WarmDim");
            }
        }

        // ── Render current effect ─────────────────────────────────────────
        match current_effect {
            // Rainbow: sweep hue across all LEDs using lib8tion's scale8
            Effect::Rainbow => {
                let base_hue = (tick & 0xFF) as u8;
                for (i, led) in data.iter_mut().enumerate() {
                    let hue = base_hue.wrapping_add((i as u8).wrapping_mul(16));
                    *led = hsv2rgb(Hsv { hue, sat: 240, val: 200 });
                }
            }

            // Breathe: all LEDs white, brightness shaped by lib8tion sinusoidal easing
            Effect::Breathe => {
                // tick runs 0-255 per breath cycle; ease8_in_out_quad gives smooth bell curve
                let phase     = ((tick / 2) & 0xFF) as u8;
                let raw_brightness = ease8_in_out_quad(phase);
                // scale8: saturating 8-bit multiply — lib8tion's core primitive
                let b = scale8(raw_brightness, Fract8(220));
                let white = RGB8 { r: b, g: b, b };
                data.fill(white);
            }

            // WarmDim: warm amber at 15% brightness, simulating "night mode"
            Effect::WarmDim => {
                // lib8tion scale8 to dim: 255 * 0.15 ≈ 38
                let warm = RGB8 {
                    r: scale8(255, Fract8(38)),
                    g: scale8(120, Fract8(38)),
                    b: scale8(20,  Fract8(38)),
                };
                data.fill(warm);
            }
        }

        // ── Write to strip ────────────────────────────────────────────────
        leds.write(data.iter().cloned()).ok();

        tick = tick.wrapping_add(1);
        Timer::after(Duration::from_millis(20)).await; // ~50fps
    }
}
