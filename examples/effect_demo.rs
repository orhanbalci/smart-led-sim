//! # effect_demo
//!
//! Port of `smart-leds-fx`'s `terminal_sim` example to the ESP32-C3 / Wokwi.
//!
//! Cycles through every [`Effect`] in [`Effect::ALL`]. Two push buttons take
//! the place of the terminal demo's left/right arrow keys:
//!
//! | Button | GPIO  | Action          |
//! |--------|-------|-----------------|
//! | Prev   | GPIO4 | previous effect |
//! | Next   | GPIO5 | next effect     |
//!
//! ## Hardware (Wokwi diagram.json)
//!
//! ```
//! ESP32-C3  GPIO8   ──►  WS2812B DIN
//! ESP32-C3  GPIO4   ──►  "Prev" button (other leg to GND)
//! ESP32-C3  GPIO5   ──►  "Next" button (other leg to GND)
//! ```

#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::Instant;

use esp_backtrace as _;
use esp_hal::{
    gpio::{Input, InputConfig, Pull},
    interrupt::software::SoftwareInterruptControl,
    rmt::Rmt,
    time::Rate,
    timer::timg::TimerGroup,
    Config,
};
use esp_hal_smartled::{smart_led_buffer, SmartLedsAdapter};
use esp_println::println;

use smart_leds::SmartLedsWrite;
use smart_leds_fx::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const NUM_LEDS: usize = 60;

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

    // "Arrow key" buttons — internal pull-ups, pressed == low
    let pull_up = InputConfig::default().with_pull(Pull::Up);
    let btn_prev = Input::new(peripherals.GPIO4, pull_up);
    let btn_next = Input::new(peripherals.GPIO5, pull_up);
    let mut prev_was_low = false;
    let mut next_was_low = false;

    let mut fx: StripFx<NUM_LEDS> = StripFx::new(200);
    let mut idx = 0usize;
    apply_effect(&mut fx, Effect::ALL[idx]);
    println!(
        "[{:>2}/{}] {}",
        idx + 1,
        Effect::ALL.len(),
        Effect::ALL[idx].name()
    );

    let boot_instant = Instant::now();

    loop {
        let prev_is_low = btn_prev.is_low();
        if prev_is_low && !prev_was_low {
            idx = idx.checked_sub(1).unwrap_or(Effect::ALL.len() - 1);
            apply_effect(&mut fx, Effect::ALL[idx]);
            println!(
                "[{:>2}/{}] {}",
                idx + 1,
                Effect::ALL.len(),
                Effect::ALL[idx].name()
            );
        }
        prev_was_low = prev_is_low;

        let next_is_low = btn_next.is_low();
        if next_is_low && !next_was_low {
            idx = (idx + 1) % Effect::ALL.len();
            apply_effect(&mut fx, Effect::ALL[idx]);
            println!(
                "[{:>2}/{}] {}",
                idx + 1,
                Effect::ALL.len(),
                Effect::ALL[idx].name()
            );
        }
        next_was_low = next_is_low;

        let now_ms = boot_instant.elapsed().as_millis();
        if fx.service(now_ms) {
            leds.write(fx.iter()).ok();
        }

        embassy_time::Timer::after(embassy_time::Duration::from_millis(5)).await;
    }
}

fn apply_effect(fx: &mut StripFx<NUM_LEDS>, effect: Effect) {
    fx.set_effect(0, effect);
    match effect {
        Effect::FireFlicker | Effect::FireFlickerSoft | Effect::FireFlickerIntense => {
            fx.set_colors(0, [rgb(255, 80, 0), rgb(180, 30, 0), BLACK]);
        }
        Effect::Rain => {
            fx.set_colors(0, [BLUE, BLACK, rgb(0, 100, 255)]);
        }
        Effect::Fade | Effect::TriFade => {
            fx.set_colors(0, [RED, BLUE, GREEN]);
        }
        _ => {
            fx.set_colors(0, [RED, BLUE, GREEN]);
        }
    }
    fx.set_speed(0, 80);
}
