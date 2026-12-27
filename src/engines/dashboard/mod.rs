pub mod climate_widget;
pub mod clock_widget;
pub mod data;
pub mod font;
pub mod geometry;
pub mod market_widget;
pub mod sysinfo_widget;
pub mod world_clock_widget;

use climate_widget::render_climate_slot;
use clock_widget::{render_analog_watch_dial, render_digital_clock, ClockMode};
use data::*;
use geometry::*;
use market_widget::render_market_ticker;
use sysinfo_widget::render_sysinfo_slot;
use world_clock_widget::render_world_clock_slot;

use crate::core::build_info::VERSION;
use crate::core::engine_contract::{
    Capabilities, ConfigField, ConfigOption, ConfigSchema, ConfigType, Engine, EngineConfig,
    EngineContext, EngineDescriptor, EngineError, EngineMetadata, Requirements, ValidationPolicy,
};
use chrono::{Datelike, Local, Timelike, Utc};
use linkme::distributed_slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// Dashboard Engine Main Struct
// ============================================================================

pub struct DashboardEngine {
    theme: i32,
    clock_mode: ClockMode,
    format_24h: String,
    temp_unit: String,
    lang: String,
    timezone: String,
    show_clock: bool,
    show_world_clock: bool,
    show_weather: bool,
    show_markets: bool,
    show_sysinfo: bool,
    show_date: bool,
    show_seconds: bool,
    smooth_seconds: bool,
    weather_city: String,
    weather_api_key: String,
    refresh_interval_min: u64,
    tracked_markets: String,
    world_clocks_str: String,
    offset_x: i32,
    offset_y: i32,

    data: Arc<Mutex<DashboardData>>,
    shared_config: Arc<RwLock<(String, String, String, u64)>>,
    worker_stop: Option<Arc<AtomicBool>>,
    needs_weather_fallback: bool,
}

impl Default for DashboardEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DashboardEngine {
    pub fn new() -> Self {
        let weather_city = "Paris, FR".to_string();
        let weather_api_key = String::new();
        let refresh_interval_min = 10u64;
        let tracked_markets = "BTC,ETH,SOL,NVDA".to_string();
        Self {
            theme: 0,
            clock_mode: ClockMode::WatchDial, // Default Analog watch face matching ESP32
            format_24h: "system".to_string(),
            temp_unit: "system".to_string(),
            lang: "system".to_string(),
            timezone: "system".to_string(),
            show_clock: true,
            show_world_clock: true,
            show_weather: true,
            show_markets: true,
            show_sysinfo: true,
            show_date: true,
            show_seconds: true,
            smooth_seconds: true,
            shared_config: Arc::new(RwLock::new((
                tracked_markets.clone(),
                weather_city.clone(),
                weather_api_key.clone(),
                refresh_interval_min,
            ))),
            weather_city,
            weather_api_key,
            refresh_interval_min,
            tracked_markets,
            world_clocks_str: "NYC,TYO,LON".to_string(),
            offset_x: 0,
            offset_y: 0,
            data: Arc::new(Mutex::new(DashboardData {
                temp_c: 21.0,
                weather_code: 800,
                weather_desc: "Clear".to_string(),
                cpu_usage: 12.0,
                ram_usage: 34.0,
                wifi_rssi: -58,
                markets: vec![
                    MarketQuote {
                        symbol: "BTC".into(),
                        price: 95400.0,
                        change_24h: 3.2,
                    },
                    MarketQuote {
                        symbol: "ETH".into(),
                        price: 3450.0,
                        change_24h: -1.1,
                    },
                    MarketQuote {
                        symbol: "SOL".into(),
                        price: 210.0,
                        change_24h: 5.4,
                    },
                    MarketQuote {
                        symbol: "NVDA".into(),
                        price: 142.5,
                        change_24h: 2.1,
                    },
                ],
                world_times: vec![
                    WorldTimeQuote {
                        code: "NYC".into(),
                        offset_hours: -5,
                    },
                    WorldTimeQuote {
                        code: "TYO".into(),
                        offset_hours: 9,
                    },
                    WorldTimeQuote {
                        code: "LON".into(),
                        offset_hours: 0,
                    },
                ],
            })),
            worker_stop: None,
            needs_weather_fallback: true,
        }
    }

    fn apply_config(&mut self, config: &dyn EngineConfig) {
        self.theme = config.get_int("theme", 0);
        let cm = config.get_string("clock_mode", "1");
        self.clock_mode = match cm.as_str() {
            "0" | "digital" => ClockMode::Digital,
            "2" | "minimal" => ClockMode::Minimal,
            _ => ClockMode::WatchDial,
        };
        self.format_24h = config.get_string("format_24h", "system");
        self.temp_unit = config.get_string("temp_unit", "system");
        self.lang = config.get_string("lang", "system");
        self.timezone = config.get_string("timezone", "system");
        self.show_clock = config.get_bool("show_clock", true);
        self.show_world_clock = config.get_bool("show_world_clock", true);
        self.show_weather = config.get_bool("show_weather", true);
        self.show_markets = config.get_bool("show_markets", true);
        self.show_sysinfo = config.get_bool("show_sysinfo", true);
        self.show_date = config.get_bool("show_date", true);
        self.show_seconds = config.get_bool("show_seconds", true);
        self.smooth_seconds = config.get_bool("smooth_seconds", true);
        self.weather_city = config.get_string("weather_city", "Paris, FR");
        self.weather_api_key = config.get_string("weather_api_key", "");
        self.refresh_interval_min = config.get_int("refresh_interval", 10).clamp(1, 60) as u64;
        self.tracked_markets = config.get_string("tracked_markets", "BTC,ETH,SOL,NVDA");
        self.world_clocks_str = config.get_string("world_clocks", "NYC,TYO,LON");
        self.offset_x = config.get_int("offset_x", 0);
        self.offset_y = config.get_int("offset_y", 0);
        self.needs_weather_fallback =
            self.weather_api_key.is_empty() || self.weather_city.is_empty();

        self.sync_shared_config();

        let parsed = parse_world_clocks(&self.world_clocks_str);
        if let Ok(mut lock) = self.data.lock() {
            if !parsed.is_empty() {
                lock.world_times = parsed;
            }
        }
    }

    fn sync_shared_config(&self) {
        if let Ok(mut cfg) = self.shared_config.write() {
            *cfg = (
                self.tracked_markets.clone(),
                self.weather_city.clone(),
                self.weather_api_key.clone(),
                self.refresh_interval_min,
            );
        }
    }

    fn inherit_weather_fallback(&mut self, ctx: &EngineContext) {
        self.needs_weather_fallback = false;
        if !self.weather_api_key.is_empty() && !self.weather_city.is_empty() {
            return;
        }
        let sys = ctx.config.settings.read();
        for inst in &sys.instances {
            if inst.engine_id == "weather" {
                let mut changed = false;
                if self.weather_api_key.is_empty() {
                    if let Some(k) = inst.config.get("api_key") {
                        if !k.trim().is_empty() {
                            self.weather_api_key = k.trim().to_string();
                            changed = true;
                        }
                    }
                }
                if self.weather_city.is_empty() {
                    if let Some(c) = inst.config.get("city") {
                        if !c.trim().is_empty() {
                            self.weather_city = c.trim().to_string();
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.sync_shared_config();
                }
                break;
            }
        }
    }

    fn stop_background_fetcher(&mut self) {
        if let Some(stop_token) = self.worker_stop.take() {
            stop_token.store(true, Ordering::SeqCst);
        }
    }

    fn spawn_background_fetcher(&mut self) {
        self.stop_background_fetcher();

        let stop_token = Arc::new(AtomicBool::new(false));
        self.worker_stop = Some(Arc::clone(&stop_token));

        let data = Arc::clone(&self.data);
        let shared_config = Arc::clone(&self.shared_config);

        thread::spawn(move || {
            use crate::api::coingecko::CoinGeckoProvider;
            use crate::api::crypto_provider::CryptoProvider;
            use crate::api::stock_provider::StockProvider;
            use std::collections::HashMap;

            let binance = crate::api::binance::BinanceProvider;
            let coingecko = CoinGeckoProvider;
            let yahoo = crate::api::yahoo_finance::YahooFinanceProvider;
            let mut last_fetch = Instant::now() - Duration::from_secs(7200);
            let mut last_sys_metrics = Instant::now() - Duration::from_secs(10);
            let mut last_markets = String::new();
            let mut last_city = String::new();
            let mut last_api_key = String::new();

            while !stop_token.load(Ordering::SeqCst) {
                // Live system metrics (CPU load, RAM usage, WiFi signal) refreshed every 2 seconds
                if last_sys_metrics.elapsed() >= Duration::from_secs(2) {
                    last_sys_metrics = Instant::now();
                    let (cpu, ram) = read_system_metrics();
                    let wifi = read_wifi_rssi();
                    if let Ok(mut lock) = data.lock() {
                        lock.cpu_usage = cpu;
                        lock.ram_usage = ram;
                        lock.wifi_rssi = wifi;
                    }
                }

                let (markets, city, api_key, refresh_min) =
                    shared_config.read().map(|g| g.clone()).unwrap_or_else(|_| {
                        (
                            "BTC,ETH,SOL,NVDA".to_string(),
                            "Paris, FR".to_string(),
                            String::new(),
                            10,
                        )
                    });
                let config_changed =
                    markets != last_markets || city != last_city || api_key != last_api_key;
                let interval = Duration::from_secs(refresh_min.max(1) * 60);

                // Web API market and weather quotes refreshed per refresh_interval or on config change
                if config_changed || last_fetch.elapsed() >= interval {
                    last_fetch = Instant::now();
                    last_markets = markets.clone();
                    last_city = city.clone();
                    last_api_key = api_key.clone();

                    let syms: Vec<String> = markets
                        .split(',')
                        .map(|s| s.trim().to_uppercase())
                        .filter(|s| !s.is_empty())
                        .collect();

                    // Step 1: Try Binance for bare symbols (fast, no rate limit, covers major & alt cryptos)
                    let mut binance_quotes: HashMap<String, (f64, f64)> = HashMap::new();
                    let mut non_binance_bare: Vec<String> = Vec::new();
                    for sym in &syms {
                        if stop_token.load(Ordering::SeqCst) {
                            break;
                        }
                        market_widget::prefetch_market_icon_8x8(sym);
                        if !is_explicit_yahoo_symbol(sym) {
                            if let Some((price, change, _)) = binance.fetch_quote(sym) {
                                binance_quotes.insert(sym.clone(), (price, change));
                            } else {
                                non_binance_bare.push(sym.clone());
                            }
                        }
                    }

                    // Step 2: Single CoinGecko GET for bare symbols missed by Binance
                    // (no Pass-2 ID fallback here so stocks like NVDA/AAPL/META never burn extra quota)
                    let mut cg_quotes = if !non_binance_bare.is_empty()
                        && !stop_token.load(Ordering::SeqCst)
                    {
                        coingecko.fetch_quotes_batch_with_options(&non_binance_bare, "USD", false)
                    } else {
                        HashMap::new()
                    };

                    // Step 3: Query Yahoo Finance only for explicit Yahoo symbols and non-Top-250 bare symbols
                    let mut yahoo_quotes: HashMap<String, (f64, f64)> = HashMap::new();
                    for sym in &syms {
                        if stop_token.load(Ordering::SeqCst) {
                            break;
                        }
                        let binance_hit = binance_quotes.get(sym).copied();
                        let cg_hit = cg_quotes.get(sym);
                        let needs_yahoo = binance_hit.is_none()
                            && (is_explicit_yahoo_symbol(sym)
                                || !cg_hit.is_some_and(is_authoritative_crypto));
                        if needs_yahoo {
                            if let Some((p, c, _)) = yahoo.fetch_quote(sym) {
                                yahoo_quotes.insert(sym.clone(), (p, c));
                            }
                        }
                    }

                    // Step 4: Only if symbols remain unresolved across Binance, CoinGecko Pass 1, and Yahoo
                    // (e.g. free-text CoinGecko IDs like "zelcash", "ergo", "bitcoin-cash", "shiba-inu"),
                    // perform one CoinGecko /coins/markets?ids=... batch query.
                    let cg_id_fallback = build_coingecko_id_fallback_list(
                        &syms,
                        &binance_quotes,
                        &cg_quotes,
                        &yahoo_quotes,
                    );
                    if !cg_id_fallback.is_empty() && !stop_token.load(Ordering::SeqCst) {
                        for (k, v) in coingecko.fetch_quotes_by_ids(&cg_id_fallback, "USD") {
                            cg_quotes.entry(k).or_insert(v);
                        }
                    }

                    let mut updated_markets = Vec::new();
                    for sym in &syms {
                        if stop_token.load(Ordering::SeqCst) {
                            break;
                        }
                        let binance_hit = binance_quotes.get(sym).copied();
                        let cg_hit = cg_quotes.get(sym);
                        let yahoo_hit = yahoo_quotes.get(sym).copied();

                        let chosen =
                            select_winning_market_quote(sym, binance_hit, cg_hit, yahoo_hit)
                                .or_else(|| {
                                    if !is_explicit_yahoo_symbol(sym) {
                                        yahoo
                                            .fetch_quote(&format!("{}-USD", sym))
                                            .map(|(p, c, _)| (p, c))
                                    } else {
                                        None
                                    }
                                });

                        if let Some((price, change)) = chosen {
                            updated_markets.push(MarketQuote {
                                symbol: sym.clone(),
                                price: price as f32,
                                change_24h: change as f32,
                            });
                        }
                    }

                    if stop_token.load(Ordering::SeqCst) {
                        break;
                    }
                    let weather_info = fetch_live_weather(&city, &api_key);

                    if let Ok(mut lock) = data.lock() {
                        if !updated_markets.is_empty() {
                            lock.markets = updated_markets;
                        }
                        if let Some((temp, code, desc)) = weather_info {
                            lock.temp_c = temp;
                            lock.weather_code = code;
                            lock.weather_desc = desc;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
    }
}

impl Engine for DashboardEngine {
    fn initialize(
        &mut self,
        context: &mut EngineContext,
        config: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        self.apply_config(config);
        self.inherit_weather_fallback(context);
        Ok(())
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        self.apply_config(config);
    }

    fn activate(&mut self) {
        self.spawn_background_fetcher();
    }

    fn deactivate(&mut self) {
        self.stop_background_fetcher();
    }

    fn is_realtime(&self) -> bool {
        true
    }

    fn update(&mut self, context: &mut EngineContext) {
        if self.needs_weather_fallback {
            self.inherit_weather_fallback(context);
        }
    }

    fn render(&mut self, ctx: &mut EngineContext) {
        let matrix = &mut *ctx.surface;
        let w = matrix.width() as i32;
        let h = matrix.height() as i32;
        if w < 16 || h < 16 {
            return;
        }

        let (sys_tz, sys_24h, sys_unit, sys_lang) = {
            let sys = ctx.config.settings.read();
            (
                sys.system.timezone.clone(),
                sys.system.format_24h,
                sys.system.temp_unit.clone(),
                sys.system.lang.clone(),
            )
        };

        let target_tz = if self.timezone.is_empty() || self.timezone == "system" {
            &sys_tz
        } else {
            &self.timezone
        };

        let active_lang = if self.lang.is_empty() || self.lang == "system" {
            &sys_lang
        } else {
            &self.lang
        };

        let theme_palette = get_dashboard_theme(self.theme);
        let utc = Utc::now();

        let (hours, minutes, seconds, sub_second, day, month) =
            if target_tz.is_empty() || target_tz == "system" {
                let now = Local::now();
                let sub = if self.smooth_seconds {
                    (now.nanosecond() as f32 / 1_000_000_000.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (
                    now.hour(),
                    now.minute(),
                    now.second(),
                    sub,
                    now.day(),
                    now.month(),
                )
            } else if let Some(tz) = crate::engines::clock::parse_tz(target_tz) {
                let localized = utc.with_timezone(&tz);
                let sub = if self.smooth_seconds {
                    (localized.nanosecond() as f32 / 1_000_000_000.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (
                    localized.hour(),
                    localized.minute(),
                    localized.second(),
                    sub,
                    localized.day(),
                    localized.month(),
                )
            } else {
                let now = Local::now();
                let sub = if self.smooth_seconds {
                    (now.nanosecond() as f32 / 1_000_000_000.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (
                    now.hour(),
                    now.minute(),
                    now.second(),
                    sub,
                    now.day(),
                    now.month(),
                )
            };

        let is_24h = match self.format_24h.as_str() {
            "12h" | "12" => false,
            "24h" | "24" => true,
            "system" | "" => sys_24h,
            _ => sys_24h,
        };

        let is_fahrenheit = match self.temp_unit.as_str() {
            "F" | "fahrenheit" => true,
            "C" | "celsius" => false,
            "system" | "" => sys_unit.eq_ignore_ascii_case("F"),
            _ => sys_unit.eq_ignore_ascii_case("F"),
        };

        let data = self.data.lock().map(|d| d.clone()).unwrap_or_default();

        let is_tate = h > (w * 3) / 2 || (w < 48 && h >= 48);
        let is_wide = w >= 128 || (w >= 48 && w >= h);

        if is_tate {
            // ================================================================
            // PORTRAIT TOWER Responsive Layout (32x64, 32x128, 64x128, 64x256)
            // ================================================================
            let mut cur_y = self.offset_y;
            let gap = 1;

            if h >= 240 {
                // Full 64x256 Tall Tower
                if self.show_clock {
                    let clock_rect = Rect::new(self.offset_x, cur_y, w, 64);
                    match self.clock_mode {
                        ClockMode::WatchDial => render_analog_watch_dial(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            sub_second,
                            day,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                        ),
                        ClockMode::Digital => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                            is_24h,
                            active_lang,
                        ),
                        ClockMode::Minimal => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            false,
                            false,
                            is_24h,
                            active_lang,
                        ),
                    }
                    cur_y += 64 + gap;
                }

                if self.show_world_clock && !data.world_times.is_empty() && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, 44);
                    render_world_clock_slot(
                        matrix,
                        &slot_rect,
                        &data.world_times,
                        seconds,
                        &utc,
                        &theme_palette,
                        is_24h,
                    );
                    cur_y += 44 + gap;
                }

                if self.show_weather && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, 54);
                    render_climate_slot(
                        matrix,
                        &slot_rect,
                        data.temp_c,
                        is_fahrenheit,
                        data.weather_code,
                        &theme_palette,
                    );
                    cur_y += 54 + gap;
                }

                if self.show_markets && !data.markets.is_empty() && cur_y < h {
                    let rem_h = h - cur_y;
                    let m_h = if self.show_sysinfo && rem_h > 24 {
                        rem_h - 16
                    } else {
                        rem_h
                    };
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, m_h);
                    render_market_ticker(
                        matrix,
                        &slot_rect,
                        &data.markets,
                        now_ms(),
                        &theme_palette,
                    );
                    cur_y += m_h + gap;
                }

                if self.show_sysinfo && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, h - cur_y);
                    render_sysinfo_slot(
                        matrix,
                        &slot_rect,
                        data.cpu_usage,
                        data.ram_usage,
                        data.wifi_rssi,
                        seconds,
                        &theme_palette,
                    );
                }
            } else if h >= 120 {
                // Medium 32x128 / 64x128 Tower (e.g. 128x32 matrix in TATE orientation)
                if self.show_clock {
                    let clock_rect = Rect::new(self.offset_x, cur_y, w, 48);
                    match self.clock_mode {
                        ClockMode::WatchDial => render_analog_watch_dial(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            sub_second,
                            day,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                        ),
                        ClockMode::Digital => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                            is_24h,
                            active_lang,
                        ),
                        ClockMode::Minimal => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            false,
                            false,
                            is_24h,
                            active_lang,
                        ),
                    }
                    cur_y += 48 + gap;
                }

                if self.show_weather && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, 36);
                    render_climate_slot(
                        matrix,
                        &slot_rect,
                        data.temp_c,
                        is_fahrenheit,
                        data.weather_code,
                        &theme_palette,
                    );
                    cur_y += 36 + gap;
                }

                if self.show_markets && !data.markets.is_empty() && cur_y < h {
                    let rem_h = h - cur_y;
                    let m_h = if self.show_sysinfo && rem_h > 24 {
                        rem_h - 16
                    } else {
                        rem_h
                    };
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, m_h);
                    render_market_ticker(
                        matrix,
                        &slot_rect,
                        &data.markets,
                        now_ms(),
                        &theme_palette,
                    );
                    cur_y += m_h + gap;
                } else if self.show_world_clock && !data.world_times.is_empty() && cur_y < h {
                    let rem_h = h - cur_y;
                    let w_h = if self.show_sysinfo && rem_h > 24 {
                        rem_h - 16
                    } else {
                        rem_h
                    };
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, w_h);
                    render_world_clock_slot(
                        matrix,
                        &slot_rect,
                        &data.world_times,
                        seconds,
                        &utc,
                        &theme_palette,
                        is_24h,
                    );
                    cur_y += w_h + gap;
                }

                if self.show_sysinfo && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, h - cur_y);
                    render_sysinfo_slot(
                        matrix,
                        &slot_rect,
                        data.cpu_usage,
                        data.ram_usage,
                        data.wifi_rssi,
                        seconds,
                        &theme_palette,
                    );
                }
            } else {
                // Small 32x64 / 64x64 Tower
                if self.show_clock {
                    let clock_h = h / 2;
                    let clock_rect = Rect::new(self.offset_x, cur_y, w, clock_h);
                    match self.clock_mode {
                        ClockMode::WatchDial => render_analog_watch_dial(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            sub_second,
                            day,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                        ),
                        ClockMode::Digital => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                            is_24h,
                            active_lang,
                        ),
                        ClockMode::Minimal => render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            false,
                            false,
                            is_24h,
                            active_lang,
                        ),
                    }
                    cur_y += clock_h + gap;
                }

                if self.show_weather && cur_y < h {
                    let slot_rect = Rect::new(self.offset_x, cur_y, w, h - cur_y);
                    render_climate_slot(
                        matrix,
                        &slot_rect,
                        data.temp_c,
                        is_fahrenheit,
                        data.weather_code,
                        &theme_palette,
                    );
                }
            }
        } else if crate::core::types::DisplayGeometry::is_landscape_4x3_family(w as u32, h as u32) {
            // ================================================================
            // 4:3 CRT COCKPIT GRID (96x72, 128x96, 192x144, 256x192, 384x288)
            // ================================================================
            let gap = if h >= 96 { 2 } else { 1 };
            let has_markets = self.show_markets && !data.markets.is_empty();
            let has_world = self.show_world_clock && !data.world_times.is_empty();
            let has_mid = (has_world && self.show_weather) || self.show_sysinfo;

            let bot_h = if has_markets {
                ((h * 22) / 100).max(16)
            } else {
                0
            };
            let rem_after_bot = h - if bot_h > 0 { bot_h + gap } else { 0 };
            let (top_h, mid_h) = if has_mid {
                let mh_band = ((rem_after_bot * 36) / 100).max(18);
                (rem_after_bot - mh_band - gap, mh_band)
            } else {
                (rem_after_bot, 0)
            };

            // 1. Top Band: Square Watch Dial / Clock on left + Weather (or World Clocks) on right
            let mut top_x = self.offset_x;
            if self.show_clock {
                let clock_w = if self.show_weather || (!has_mid && has_world) {
                    top_h.min(w / 2)
                } else {
                    w
                };
                let clock_rect = Rect::new(top_x, self.offset_y, clock_w, top_h);
                match self.clock_mode {
                    ClockMode::WatchDial => render_analog_watch_dial(
                        matrix,
                        &clock_rect,
                        hours,
                        minutes,
                        seconds,
                        sub_second,
                        day,
                        &theme_palette,
                        self.show_seconds,
                        self.show_date,
                    ),
                    ClockMode::Digital => render_digital_clock(
                        matrix,
                        &clock_rect,
                        hours,
                        minutes,
                        seconds,
                        day,
                        month,
                        &theme_palette,
                        self.show_seconds,
                        self.show_date,
                        is_24h,
                        active_lang,
                    ),
                    ClockMode::Minimal => render_digital_clock(
                        matrix,
                        &clock_rect,
                        hours,
                        minutes,
                        seconds,
                        day,
                        month,
                        &theme_palette,
                        false,
                        false,
                        is_24h,
                        active_lang,
                    ),
                }
                top_x += clock_w + gap;
            }

            let top_right_w = (self.offset_x + w) - top_x;
            if top_right_w >= 16 {
                let right_rect = Rect::new(top_x, self.offset_y, top_right_w, top_h);
                if self.show_weather {
                    render_climate_slot(
                        matrix,
                        &right_rect,
                        data.temp_c,
                        is_fahrenheit,
                        data.weather_code,
                        &theme_palette,
                    );
                } else if has_world {
                    render_world_clock_slot(
                        matrix,
                        &right_rect,
                        &data.world_times,
                        seconds,
                        &utc,
                        &theme_palette,
                        is_24h,
                    );
                }
            }

            // 2. Middle Band: World Clocks + SysInfo side-by-side across full width
            if mid_h > 0 {
                let mid_y = self.offset_y + top_h + gap;
                let world_in_mid = has_world && self.show_weather;
                if world_in_mid && self.show_sysinfo {
                    let left_w = (w - gap) / 2;
                    let right_w = w - gap - left_w;
                    let w_rect = Rect::new(self.offset_x, mid_y, left_w, mid_h);
                    render_world_clock_slot(
                        matrix,
                        &w_rect,
                        &data.world_times,
                        seconds,
                        &utc,
                        &theme_palette,
                        is_24h,
                    );
                    let s_rect = Rect::new(self.offset_x + left_w + gap, mid_y, right_w, mid_h);
                    render_sysinfo_slot(
                        matrix,
                        &s_rect,
                        data.cpu_usage,
                        data.ram_usage,
                        data.wifi_rssi,
                        seconds,
                        &theme_palette,
                    );
                } else if world_in_mid {
                    let w_rect = Rect::new(self.offset_x, mid_y, w, mid_h);
                    render_world_clock_slot(
                        matrix,
                        &w_rect,
                        &data.world_times,
                        seconds,
                        &utc,
                        &theme_palette,
                        is_24h,
                    );
                } else if self.show_sysinfo {
                    let s_rect = Rect::new(self.offset_x, mid_y, w, mid_h);
                    render_sysinfo_slot(
                        matrix,
                        &s_rect,
                        data.cpu_usage,
                        data.ram_usage,
                        data.wifi_rssi,
                        seconds,
                        &theme_palette,
                    );
                }
            }

            // 3. Bottom Band: Full-Width Infinite Market Ticker
            if bot_h > 0 {
                let bot_y = self.offset_y + h - bot_h;
                let bot_rect = Rect::new(self.offset_x, bot_y, w, bot_h);
                render_market_ticker(matrix, &bot_rect, &data.markets, now_ms(), &theme_palette);
            }
        } else if is_wide {
            // ================================================================
            // WIDESCREEN Responsive Geometry (128x32, 128x64, 256x64)
            // ================================================================
            let has_top_widgets = self.show_world_clock || self.show_weather || self.show_sysinfo;
            let has_bot_widgets = self.show_markets;

            let gap = if h >= 64 { 2 } else { 1 };
            let clock_w = (h.min(if w >= 200 { 64 } else { w / 3 })).min(w);
            let content_x = if self.show_clock { clock_w + gap } else { 0 };
            let content_w = w - content_x;

            // 1. Clock Placement (Occupies left column)
            if self.show_clock {
                let clock_rect = Rect::new(self.offset_x, self.offset_y, clock_w, h);
                match self.clock_mode {
                    ClockMode::WatchDial => {
                        render_analog_watch_dial(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            sub_second,
                            day,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                        );
                    }
                    ClockMode::Digital => {
                        render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            self.show_seconds,
                            self.show_date,
                            is_24h,
                            active_lang,
                        );
                    }
                    ClockMode::Minimal => {
                        render_digital_clock(
                            matrix,
                            &clock_rect,
                            hours,
                            minutes,
                            seconds,
                            day,
                            month,
                            &theme_palette,
                            false,
                            false,
                            is_24h,
                            active_lang,
                        );
                    }
                }
            }

            // 2. Right Content Area (Dual Row: Top Row + Bottom Row)
            if content_w > 10 {
                let (top_y, top_h, bot_y, bot_h) = if has_top_widgets && has_bot_widgets {
                    let th = (h - gap) / 2;
                    let by = th + gap;
                    let bh = h - by;
                    (0, th, by, bh)
                } else if has_top_widgets {
                    (0, h, 0, 0)
                } else {
                    (0, 0, 0, h)
                };

                // --- TOP ROW WIDGETS ---
                if top_h > 0 {
                    let top_count = (if self.show_world_clock { 1 } else { 0 })
                        + (if self.show_weather { 1 } else { 0 })
                        + (if self.show_sysinfo { 1 } else { 0 });

                    let mut cur_top_x = content_x + self.offset_x;
                    let total_gaps = (top_count - 1).max(0) * gap;
                    let avail_top_w = content_w - total_gaps;
                    let mut rem_avail_w = avail_top_w;
                    let mut left_to_place = top_count;

                    // World Clocks Slot
                    if self.show_world_clock && !data.world_times.is_empty() && left_to_place > 0 {
                        let slot_w = if left_to_place == 1 {
                            rem_avail_w
                        } else {
                            avail_top_w / top_count
                        };

                        let slot_rect =
                            Rect::new(cur_top_x, top_y + self.offset_y, slot_w.max(10), top_h);
                        render_world_clock_slot(
                            matrix,
                            &slot_rect,
                            &data.world_times,
                            seconds,
                            &utc,
                            &theme_palette,
                            is_24h,
                        );

                        cur_top_x += slot_rect.w + gap;
                        rem_avail_w -= slot_rect.w;
                        left_to_place -= 1;
                    }

                    // Climate / Weather Slot
                    if self.show_weather && left_to_place > 0 {
                        let slot_w = if left_to_place == 1 {
                            rem_avail_w
                        } else {
                            avail_top_w / top_count
                        };
                        let slot_rect =
                            Rect::new(cur_top_x, top_y + self.offset_y, slot_w.max(10), top_h);
                        render_climate_slot(
                            matrix,
                            &slot_rect,
                            data.temp_c,
                            is_fahrenheit,
                            data.weather_code,
                            &theme_palette,
                        );

                        cur_top_x += slot_rect.w + gap;
                        rem_avail_w -= slot_rect.w;
                        left_to_place -= 1;
                    }

                    // System Vitals Slot
                    if self.show_sysinfo && left_to_place > 0 {
                        let slot_rect =
                            Rect::new(cur_top_x, top_y + self.offset_y, rem_avail_w.max(10), top_h);
                        render_sysinfo_slot(
                            matrix,
                            &slot_rect,
                            data.cpu_usage,
                            data.ram_usage,
                            data.wifi_rssi,
                            seconds,
                            &theme_palette,
                        );
                    }
                }

                // --- BOTTOM ROW: INFINITE MARKET TICKER ---
                if bot_h > 0 && self.show_markets && !data.markets.is_empty() {
                    let bot_rect = Rect::new(
                        content_x + self.offset_x,
                        bot_y + self.offset_y,
                        content_w,
                        bot_h,
                    );
                    render_market_ticker(
                        matrix,
                        &bot_rect,
                        &data.markets,
                        now_ms(),
                        &theme_palette,
                    );
                }
            }
        }
    }
}

// ============================================================================
// Registration via Distributed Slice (ESP32-Aligned Schema)
// ============================================================================

#[distributed_slice(crate::core::registry::ENGINES)]
fn register_dashboard_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "dashboard",
            name: "Dashboard Engine",
            category: "info",
            version: VERSION,
        },
        capabilities: Capabilities {
            realtime: true,
            ..Default::default()
        },
        requirements: Requirements {
            needs_network: true,
            ..Default::default()
        },
        available: true,
        unavailable_reason: None,
        schema: ConfigSchema {
            fields: vec![
                ConfigField {
                    id: "theme",
                    field_type: ConfigType::Options,
                    label: "Color Theme",
                    description: "Select visual color theme palette",
                    default_value: "0",
                    options: Some(vec![
                        ConfigOption {
                            label: "Cyberpunk Neon",
                            value: "0",
                        },
                        ConfigOption {
                            label: "Amber HUD",
                            value: "1",
                        },
                        ConfigOption {
                            label: "Luxury Ice Blue",
                            value: "2",
                        },
                        ConfigOption {
                            label: "Matrix Green",
                            value: "3",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "clock_mode",
                    field_type: ConfigType::Options,
                    label: "Clock Style",
                    description: "Display as Digital Modern, Pixel-Art Watch Dial or Minimal",
                    default_value: "1",
                    options: Some(vec![
                        ConfigOption {
                            label: "Digital Modern",
                            value: "0",
                        },
                        ConfigOption {
                            label: "Pixel-Art Watch Dial",
                            value: "1",
                        },
                        ConfigOption {
                            label: "Minimal",
                            value: "2",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "timezone",
                    field_type: ConfigType::Options,
                    label: "Timezone",
                    description: "Select timezone or device system setting",
                    default_value: "system",
                    options_endpoint: Some("/api/timezones"),
                    validation_policy: ValidationPolicy::Accept,
                    ..Default::default()
                },
                ConfigField {
                    id: "format_24h",
                    field_type: ConfigType::Options,
                    label: "Time Format",
                    description: "24-hour or 12-hour time format",
                    default_value: "system",
                    options: Some(vec![
                        ConfigOption {
                            label: "System Setting",
                            value: "system",
                        },
                        ConfigOption {
                            label: "24 Hours (23:59)",
                            value: "24h",
                        },
                        ConfigOption {
                            label: "12 Hours (11:59 PM)",
                            value: "12h",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "temp_unit",
                    field_type: ConfigType::Options,
                    label: "Temperature Unit",
                    description: "Celsius (°C) or Fahrenheit (°F)",
                    default_value: "system",
                    options: Some(vec![
                        ConfigOption {
                            label: "System Setting",
                            value: "system",
                        },
                        ConfigOption {
                            label: "Celsius (°C)",
                            value: "C",
                        },
                        ConfigOption {
                            label: "Fahrenheit (°F)",
                            value: "F",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "lang",
                    field_type: ConfigType::Options,
                    label: "Language",
                    description: "Language for dashboard strings and dates",
                    default_value: "system",
                    options: Some(vec![
                        ConfigOption {
                            label: "System Setting",
                            value: "system",
                        },
                        ConfigOption {
                            label: "English",
                            value: "en",
                        },
                        ConfigOption {
                            label: "Français",
                            value: "fr",
                        },
                        ConfigOption {
                            label: "Español",
                            value: "es",
                        },
                    ]),
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_clock",
                    field_type: ConfigType::Boolean,
                    label: "Show Clock",
                    description: "Display main clock widget",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_world_clock",
                    field_type: ConfigType::Boolean,
                    label: "Show World Clocks",
                    description: "Display secondary timezones (NYC, TYO, LON...)",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "world_clocks",
                    field_type: ConfigType::String,
                    label: "World Timezones",
                    description: "Comma-separated list of timezone codes (e.g. NYC,TYO,LON,PAR)",
                    default_value: "NYC,TYO,LON",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_weather",
                    field_type: ConfigType::Boolean,
                    label: "Show Weather",
                    description: "Display outdoor weather & temperature",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "weather_city",
                    field_type: ConfigType::String,
                    label: "Weather City",
                    description:
                        "City name for weather forecast (e.g. Paris, London, Tokyo, New York)",
                    default_value: "Paris, FR",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "weather_api_key",
                    field_type: ConfigType::String,
                    label: "Weather API Key",
                    description: "Optional OpenWeatherMap key (falls back to free Open-Meteo)",
                    default_value: "",
                    validation_policy: ValidationPolicy::Accept,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_markets",
                    field_type: ConfigType::Boolean,
                    label: "Show Markets / Stocks",
                    description: "Display rolling crypto and stock ticker badges",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "tracked_markets",
                    field_type: ConfigType::String,
                    label: "Tracked Markets",
                    description: "Comma-separated list of symbols (e.g. BTC,ETH,SOL,NVDA)",
                    default_value: "BTC,ETH,SOL,NVDA",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "refresh_interval",
                    field_type: ConfigType::Integer,
                    label: "Refresh Interval (min)",
                    description: "Weather and market data refresh rate in minutes",
                    default_value: "10",
                    min_val: Some("1"),
                    max_val: Some("60"),
                    step: Some("1"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_sysinfo",
                    field_type: ConfigType::Boolean,
                    label: "Show System Vitals",
                    description: "Display CPU, RAM & WiFi metrics",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_date",
                    field_type: ConfigType::Boolean,
                    label: "Show Date",
                    description: "Display date badge",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "show_seconds",
                    field_type: ConfigType::Boolean,
                    label: "Show Seconds",
                    description: "Display seconds in clock",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "smooth_seconds",
                    field_type: ConfigType::Boolean,
                    label: "Smooth Seconds",
                    description: "Smooth sweeping seconds vs crisp ticks",
                    default_value: "true",
                    validation_policy: ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                ConfigField {
                    id: "offset_x",
                    field_type: ConfigType::Integer,
                    label: "Offset X",
                    description: "Horizontal pixel shift",
                    default_value: "0",
                    min_val: Some("-64"),
                    max_val: Some("64"),
                    step: Some("1"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
                ConfigField {
                    id: "offset_y",
                    field_type: ConfigType::Integer,
                    label: "Offset Y",
                    description: "Vertical pixel shift",
                    default_value: "0",
                    min_val: Some("-32"),
                    max_val: Some("32"),
                    step: Some("1"),
                    validation_policy: ValidationPolicy::Clamp,
                    ..Default::default()
                },
            ],
        },
        factory: || -> Box<dyn Engine> { Box::new(DashboardEngine::new()) },
    }
}

const CRYPTO_PRIORITY_RANK_LIMIT: u32 = 250;

fn is_explicit_yahoo_symbol(sym: &str) -> bool {
    sym.contains('-') || sym.contains('.') || sym.contains('^') || sym.contains('=')
}

fn is_strict_yahoo_only_symbol(sym: &str) -> bool {
    if sym.contains('.') || sym.contains('^') || sym.contains('=') {
        return true;
    }
    if let Some((_, suffix)) = sym.rsplit_once('-') {
        return matches!(
            suffix.to_ascii_uppercase().as_str(),
            "USD" | "EUR" | "GBP" | "JPY" | "CAD" | "AUD" | "CHF" | "BTC" | "ETH"
        );
    }
    false
}

fn is_authoritative_crypto(quote: &crate::api::coingecko::MarketQuoteData) -> bool {
    quote.price > 0.0
        && matches!(
            quote.market_cap_rank,
            Some(rank) if (1..=CRYPTO_PRIORITY_RANK_LIMIT).contains(&rank)
        )
}

fn build_coingecko_id_fallback_list(
    syms: &[String],
    binance_quotes: &std::collections::HashMap<String, (f64, f64)>,
    cg_quotes: &std::collections::HashMap<String, crate::api::coingecko::MarketQuoteData>,
    yahoo_quotes: &std::collections::HashMap<String, (f64, f64)>,
) -> Vec<String> {
    syms.iter()
        .filter(|sym| {
            !sym.is_empty()
                && !is_strict_yahoo_only_symbol(sym)
                && !binance_quotes.contains_key(*sym)
                && !cg_quotes.get(*sym).is_some_and(|q| q.price > 0.0)
                && !yahoo_quotes.contains_key(*sym)
        })
        .cloned()
        .collect()
}

fn select_winning_market_quote(
    sym: &str,
    binance_hit: Option<(f64, f64)>,
    cg_hit: Option<&crate::api::coingecko::MarketQuoteData>,
    yahoo_hit: Option<(f64, f64)>,
) -> Option<(f64, f64)> {
    let explicit_yahoo = is_explicit_yahoo_symbol(sym);
    let strict_yahoo_only = is_strict_yahoo_only_symbol(sym);
    if !explicit_yahoo {
        if let Some(hit) = binance_hit {
            return Some(hit);
        }
        if let Some(cg) = cg_hit.filter(|q| is_authoritative_crypto(q)) {
            return Some((cg.price, cg.change_24h));
        }
    }
    if let Some(hit) = yahoo_hit {
        return Some(hit);
    }
    if !strict_yahoo_only {
        if let Some(cg) = cg_hit.filter(|q| q.price > 0.0) {
            return Some((cg.price, cg.change_24h));
        }
    }
    None
}

#[cfg(test)]
mod market_routing_tests {
    use super::*;
    use crate::api::coingecko::MarketQuoteData;
    use std::collections::HashMap;

    fn cg_quote(price: f64, rank: Option<u32>) -> MarketQuoteData {
        MarketQuoteData {
            price,
            change_24h: 1.5,
            image_url: None,
            market_cap_rank: rank,
            coin_id: None,
        }
    }

    #[test]
    fn test_explicit_yahoo_syntax_detection() {
        assert!(is_explicit_yahoo_symbol("BTC-USD"));
        assert!(is_explicit_yahoo_symbol("XNO-USD"));
        assert!(is_explicit_yahoo_symbol("BRK.B"));
        assert!(is_explicit_yahoo_symbol("^GSPC"));
        assert!(is_explicit_yahoo_symbol("BITCOIN-CASH"));
        assert!(!is_explicit_yahoo_symbol("BTC"));
        assert!(!is_explicit_yahoo_symbol("XNO"));
        assert!(!is_explicit_yahoo_symbol("NVDA"));

        assert!(is_strict_yahoo_only_symbol("BTC-USD"));
        assert!(is_strict_yahoo_only_symbol("BRK.B"));
        assert!(is_strict_yahoo_only_symbol("^GSPC"));
        assert!(is_strict_yahoo_only_symbol("EURUSD=X"));
        assert!(!is_strict_yahoo_only_symbol("BITCOIN-CASH"));
        assert!(!is_strict_yahoo_only_symbol("SHIBA-INU"));
        assert!(!is_strict_yahoo_only_symbol("ZELCASH"));
    }

    #[test]
    fn test_dashboard_mixed_routing_matches_esp32_parity() {
        // Top-250 crypto (TAO) wins over coincidental Yahoo ETF even when Binance is unavailable (451)
        let tao_cg = cg_quote(420.0, Some(35));
        assert_eq!(
            select_winning_market_quote("TAO", None, Some(&tao_cg), Some((12.0, -0.5))),
            Some((420.0, 1.5))
        );

        // Stock (META) wins over rank #950 Metadium token on CoinGecko
        let meta_cg = cg_quote(0.03, Some(950));
        assert_eq!(
            select_winning_market_quote("META", None, Some(&meta_cg), Some((610.0, 0.9))),
            Some((610.0, 0.9))
        );

        // Long-tail crypto (XNO #528) resolves via CoinGecko when Yahoo returns 404
        let xno_cg = cg_quote(0.85, Some(528));
        assert_eq!(
            select_winning_market_quote("XNO", None, Some(&xno_cg), None),
            Some((0.85, 1.5))
        );

        // Hyphenated CoinGecko ID (BITCOIN-CASH) resolves via post-Yahoo CoinGecko ID fallback
        let bch_cg = cg_quote(480.0, Some(18));
        assert_eq!(
            select_winning_market_quote("BITCOIN-CASH", None, Some(&bch_cg), None),
            Some((480.0, 1.5))
        );

        // Post-Yahoo CoinGecko ID fallback skips resolved stocks/cryptos and strict Yahoo-only symbols
        let syms: Vec<String> = ["BTC", "NVDA", "XNO", "ZELCASH", "BITCOIN-CASH", "BRK.B"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut bn = HashMap::new();
        bn.insert("BTC".to_string(), (90000.0, 2.0));
        let mut cg = HashMap::new();
        cg.insert("XNO".to_string(), cg_quote(0.85, Some(528)));
        let mut yh = HashMap::new();
        yh.insert("NVDA".to_string(), (135.0, 1.2));
        let fallback = build_coingecko_id_fallback_list(&syms, &bn, &cg, &yh);
        assert_eq!(
            fallback,
            vec!["ZELCASH".to_string(), "BITCOIN-CASH".to_string()]
        );

        // Explicit Yahoo pair (XNO-USD) always routes to Yahoo
        assert_eq!(
            select_winning_market_quote(
                "XNO-USD",
                Some((0.99, 0.0)),
                Some(&xno_cg),
                Some((0.84, 3.0))
            ),
            Some((0.84, 3.0))
        );
    }
}
