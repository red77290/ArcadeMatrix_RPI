use crate::api::{CryptoProvider, PriceHistory, Timeframe};
use crate::core::engine_contract::{
    Capabilities, ConfigSchema, Engine, EngineConfig, EngineContext, EngineDescriptor, EngineError,
    EngineMetadata, Requirements,
};
use crate::core::matrix::IDrawingSurface;
use crate::engines::dashboard::font::{draw_text_clipped, draw_text_scaled};
use crate::engines::renderers::{
    draw_fast_hline, draw_fast_vline, draw_round_rect, draw_scrolling_text, draw_sparkline,
    fill_round_rect,
};
use linkme::distributed_slice;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoPage {
    Info,
    Chart,
}

#[derive(Clone, Debug)]
pub struct CachedQuote {
    price: f64,
    change_24h: f64,
    last_fetch: Instant,
    has_data: bool,
    image_url: Option<String>,
}

#[derive(Default)]
struct PendingCryptoUpdates {
    quotes: HashMap<String, CachedQuote>,
    histories: HashMap<(String, Timeframe), (PriceHistory, Instant)>,
    icons: HashMap<String, image::RgbaImage>,
}

pub struct CryptoEngine {
    cache: HashMap<String, CachedQuote>,
    history_cache: HashMap<(String, Timeframe), (PriceHistory, Instant)>,
    icon_cache: HashMap<String, Option<image::RgbaImage>>,
    last_quote_attempt: HashMap<String, Instant>,
    last_history_attempt: HashMap<(String, Timeframe), Instant>,
    last_icon_attempt: HashMap<String, Instant>,
    providers: Arc<RwLock<Vec<Box<dyn CryptoProvider>>>>,
    pending_updates: Arc<Mutex<PendingCryptoUpdates>>,
    is_fetching: Arc<AtomicBool>,
    current_index: usize,
    current_page: CryptoPage,
    symbols_shown_this_cycle: usize,
    last_page_switch: Instant,
    symbols: Vec<String>,
    currency: String,
    cache_ttl_min: u32,
    show_chart: bool,
    chart_timeframe: Timeframe,
    page_seconds: u64,
    symbol_start_time: Instant,
    last_rendered_symbol: String,
    last_rendered_page: CryptoPage,
}

impl CryptoEngine {
    pub fn new(_w: u32, _h: u32) -> Self {
        Self {
            cache: HashMap::new(),
            history_cache: HashMap::new(),
            icon_cache: HashMap::new(),
            last_quote_attempt: HashMap::new(),
            last_history_attempt: HashMap::new(),
            last_icon_attempt: HashMap::new(),
            providers: Arc::new(RwLock::new(Vec::new())),
            pending_updates: Arc::new(Mutex::new(PendingCryptoUpdates::default())),
            is_fetching: Arc::new(AtomicBool::new(false)),
            current_index: 0,
            current_page: CryptoPage::Info,
            symbols_shown_this_cycle: 0,
            last_page_switch: Instant::now(),
            symbols: vec![],
            currency: "USD".to_string(),
            cache_ttl_min: 1,
            show_chart: true,
            chart_timeframe: Timeframe::Daily,
            page_seconds: 5,
            symbol_start_time: Instant::now(),
            last_rendered_symbol: String::new(),
            last_rendered_page: CryptoPage::Info,
        }
    }

    pub fn add_provider(&mut self, provider: Box<dyn CryptoProvider>) {
        if let Ok(mut list) = self.providers.write() {
            list.push(provider);
        }
    }

    pub fn currency_symbol(&self) -> &'static str {
        match self.currency.as_str() {
            "EUR" => "E",
            "GBP" => "L",
            "JPY" => "Y",
            _ => "$",
        }
    }

    /// Parse the instance config into engine state. Shared by `initialize()`
    /// and `on_config_changed()` so edits apply live without an app restart.
    fn apply_config(&mut self, config: &dyn EngineConfig) {
        let sym_str = config.get_string("symbols", "BTC,ETH");
        self.symbols = sym_str
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let new_curr = config.get_string("currency", "USD").to_uppercase();
        if self.currency != new_curr {
            self.currency = new_curr;
            self.cache.clear();
            self.history_cache.clear();
            self.last_quote_attempt.clear();
            self.last_history_attempt.clear();
        }

        self.cache_ttl_min = config.get_int("cache_ttl_min", 1) as u32;
        self.show_chart = config.get_bool("show_chart", true);
        self.chart_timeframe =
            Timeframe::from_str_opt(&config.get_string("chart_timeframe", "daily"));
        self.page_seconds = config.get_int("page_seconds", 5).clamp(3, 30) as u64;

        // Keep the cursor in range after the symbol list shrinks.
        if self.symbols.is_empty() {
            self.current_index = 0;
            self.symbols_shown_this_cycle = 0;
        } else {
            self.current_index %= self.symbols.len();
        }
    }

    #[inline]
    fn is_unified_ultrawide_32(width: u32, height: u32) -> bool {
        width >= 160 && (32..64).contains(&height)
    }

    fn advance_page_if_due(&mut self, width: u32, height: u32) {
        if self.symbols.is_empty() {
            return;
        }
        let page_duration = Duration::from_secs(self.page_seconds);
        if self.last_page_switch.elapsed() < page_duration {
            return;
        }
        self.last_page_switch = Instant::now();

        if self.symbols_shown_this_cycle >= self.symbols.len() {
            self.symbols_shown_this_cycle = 0;
            self.current_index = 0;
            self.current_page = CryptoPage::Info;
            return;
        }

        if height >= 64 || Self::is_unified_ultrawide_32(width, height) || !self.show_chart {
            self.current_page = CryptoPage::Info;
            self.symbols_shown_this_cycle += 1;
            if self.symbols_shown_this_cycle < self.symbols.len() {
                self.current_index = (self.current_index + 1) % self.symbols.len();
            }
        } else {
            match self.current_page {
                CryptoPage::Info => {
                    let sym = &self.symbols[self.current_index % self.symbols.len()];
                    let has_chart_data = self
                        .history_cache
                        .get(&(sym.clone(), self.chart_timeframe))
                        .map_or(false, |(hist, _)| hist.points.len() > 1);
                    if has_chart_data {
                        self.current_page = CryptoPage::Chart;
                    } else {
                        self.symbols_shown_this_cycle += 1;
                        if self.symbols_shown_this_cycle < self.symbols.len() {
                            self.current_index = (self.current_index + 1) % self.symbols.len();
                        }
                    }
                }
                CryptoPage::Chart => {
                    self.current_page = CryptoPage::Info;
                    self.symbols_shown_this_cycle += 1;
                    if self.symbols_shown_this_cycle < self.symbols.len() {
                        self.current_index = (self.current_index + 1) % self.symbols.len();
                    }
                }
            }
        }
    }

    fn drain_pending_updates(&mut self) {
        if let Ok(mut pending) = self.pending_updates.try_lock() {
            for (sym, quote) in pending.quotes.drain() {
                self.cache.insert(sym, quote);
            }
            for (key, hist) in pending.histories.drain() {
                self.history_cache.insert(key, hist);
            }
            for (key, img) in pending.icons.drain() {
                self.icon_cache.insert(key, Some(img));
            }
        }
    }

    fn decode_and_crop_icon(icon_path: &str, size: u32) -> Option<image::RgbaImage> {
        if let Ok(img) = image::open(icon_path) {
            let rgba = img.into_rgba8();
            let mut min_x = rgba.width();
            let mut min_y = rgba.height();
            let mut max_x = 0;
            let mut max_y = 0;

            for (x, y, pixel) in rgba.enumerate_pixels() {
                if pixel[3] > 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }

            let mut final_img = rgba.clone();
            if min_x <= max_x && min_y <= max_y {
                let crop_w = max_x - min_x + 1;
                let crop_h = max_y - min_y + 1;
                let mut cropped = image::RgbaImage::new(crop_w, crop_h);
                for y in 0..crop_h {
                    for x in 0..crop_w {
                        cropped.put_pixel(x, y, *rgba.get_pixel(min_x + x, min_y + y));
                    }
                }
                final_img = cropped;
            }

            let resized = image::imageops::resize(
                &final_img,
                size,
                size,
                image::imageops::FilterType::Triangle,
            );
            return Some(resized);
        }
        None
    }

    fn get_cached_or_disk_icon(&mut self, symbol: &str, size: u32) -> Option<image::RgbaImage> {
        let key = format!("{}_{}", symbol.to_uppercase(), size);
        if let Some(entry) = self.icon_cache.get(&key) {
            return entry.clone();
        }
        let icon_path = format!("data/crypto_icons/{}.png", symbol.to_lowercase());
        let decoded = if Path::new(&icon_path).exists() {
            Self::decode_and_crop_icon(&icon_path, size)
        } else {
            None
        };
        self.icon_cache.insert(key, decoded.clone());
        decoded
    }

    fn poll_market_state(
        &mut self,
        symbol: &str,
        ttl_min: u64,
        tf: Timeframe,
        want_history: bool,
        icon_size: u32,
    ) -> (
        f64,
        f64,
        bool,
        Option<PriceHistory>,
        Option<image::RgbaImage>,
    ) {
        self.drain_pending_updates();
        let now = Instant::now();
        let ttl_secs = (if ttl_min > 0 { ttl_min } else { 1 }) * 60;

        let mut price = 0.0;
        let mut change = 0.0;
        let mut has_data = false;
        let mut image_url = None;
        let mut quote_expired = true;

        if let Some(c) = self.cache.get(symbol) {
            if c.has_data {
                price = c.price;
                change = c.change_24h;
                has_data = true;
                image_url = c.image_url.clone();
                if now.duration_since(c.last_fetch).as_secs() < ttl_secs {
                    quote_expired = false;
                }
            }
        }

        let hist_ttl_secs = match tf {
            Timeframe::Hourly => 60,
            Timeframe::Daily => 300,
            Timeframe::Weekly => 1800,
            Timeframe::Monthly => 7200,
        };
        let mut history_opt = None;
        let mut hist_expired = want_history;
        if want_history {
            if let Some((hist, ts)) = self.history_cache.get(&(symbol.to_string(), tf)) {
                history_opt = Some(hist.clone());
                if now.duration_since(*ts).as_secs() < hist_ttl_secs {
                    hist_expired = false;
                }
            }
        }

        let icon = self.get_cached_or_disk_icon(symbol, icon_size);
        let icon_key = format!("{}_{}", symbol.to_uppercase(), icon_size);
        let needs_icon = icon.is_none()
            && image_url.is_some()
            && self
                .last_icon_attempt
                .get(&icon_key)
                .map_or(true, |t| now.duration_since(*t).as_secs() >= 60);

        let has_providers = self.providers.read().map_or(false, |p| !p.is_empty());
        let needs_quote = has_providers
            && quote_expired
            && self
                .last_quote_attempt
                .get(symbol)
                .map_or(true, |t| now.duration_since(*t).as_secs() >= 60);
        let needs_hist = has_providers
            && hist_expired
            && self
                .last_history_attempt
                .get(&(symbol.to_string(), tf))
                .map_or(true, |t| now.duration_since(*t).as_secs() >= 60);

        if (needs_quote || needs_hist || needs_icon)
            && !self.is_fetching.swap(true, Ordering::SeqCst)
        {
            if needs_quote {
                self.last_quote_attempt.insert(symbol.to_string(), now);
            }
            if needs_hist {
                self.last_history_attempt
                    .insert((symbol.to_string(), tf), now);
            }
            if needs_icon {
                self.last_icon_attempt.insert(icon_key.clone(), now);
            }

            let sym_owned = symbol.to_string();
            let curr_owned = self.currency.clone();
            let providers = Arc::clone(&self.providers);
            let pending = Arc::clone(&self.pending_updates);
            let is_fetching = Arc::clone(&self.is_fetching);
            let known_img_url = image_url.clone();

            std::thread::spawn(move || {
                let mut fetched_img_url = known_img_url;
                if needs_quote {
                    if let Ok(prov_list) = providers.read() {
                        for provider in prov_list.iter() {
                            if let Some((p, chg, img)) =
                                provider.fetch_quote_currency(&sym_owned, &curr_owned)
                            {
                                if p > 0.0 {
                                    if img.is_some() {
                                        fetched_img_url = img.clone();
                                    }
                                    if let Ok(mut guard) = pending.lock() {
                                        guard.quotes.insert(
                                            sym_owned.clone(),
                                            CachedQuote {
                                                price: p,
                                                change_24h: chg,
                                                last_fetch: Instant::now(),
                                                has_data: true,
                                                image_url: img,
                                            },
                                        );
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }

                if needs_hist {
                    if let Ok(prov_list) = providers.read() {
                        for provider in prov_list.iter() {
                            if let Some(hist) =
                                provider.fetch_history_currency(&sym_owned, tf, &curr_owned)
                            {
                                if let Ok(mut guard) = pending.lock() {
                                    guard
                                        .histories
                                        .insert((sym_owned.clone(), tf), (hist, Instant::now()));
                                }
                                break;
                            }
                        }
                    }
                }

                let icon_path = format!("data/crypto_icons/{}.png", sym_owned.to_lowercase());
                if (needs_icon || !Path::new(&icon_path).exists()) && fetched_img_url.is_some() {
                    if let Some(u) = fetched_img_url {
                        let proxy_url = format!("https://wsrv.nl/?url={}&w=16&h=16&output=png", u);
                        let client = crate::core::memory::fast_http_client();
                        if let Ok(resp) = client.get(&proxy_url).send() {
                            if resp.status().is_success() {
                                if let Ok(bytes) = resp.bytes() {
                                    let _ = std::fs::create_dir_all("data/crypto_icons");
                                    let _ = std::fs::write(&icon_path, &bytes);
                                }
                            }
                        }
                        if let Some(decoded) = Self::decode_and_crop_icon(&icon_path, icon_size) {
                            if let Ok(mut guard) = pending.lock() {
                                guard.icons.insert(icon_key, decoded);
                            }
                        }
                    }
                }

                is_fetching.store(false, Ordering::SeqCst);
            });
        }

        (price, change, has_data, history_opt, icon)
    }

    fn format_price(&self, success: bool, price: f64) -> String {
        self.format_price_localized(success, price, "en")
    }

    fn format_price_localized(&self, success: bool, price: f64, lang: &str) -> String {
        let cur_sym = self.currency_symbol();
        if !success || price <= 0.0 {
            crate::core::i18n::t(lang, "loading").to_string()
        } else if price >= 1000.0 {
            format!("{}{:.0}", cur_sym, price)
        } else if price >= 1.0 {
            format!("{}{:.2}", cur_sym, price)
        } else if price >= 0.001 {
            format!("{}{:.4}", cur_sym, price)
        } else {
            format!("{}{:.6}", cur_sym, price)
        }
    }

    fn render_quote(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        cached_img: Option<&image::RgbaImage>,
        elapsed_ms: u128,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let m_h = matrix.height() as i32;

        let icon_x = 2;
        let mut icon_y = (m_h - 16) / 2;
        if icon_y < 0 {
            icon_y = 0;
        }

        draw_crypto_icon(matrix, symbol, icon_x, icon_y, 16, cached_img);

        if m_w < 48 {
            draw_scrolling_text(
                matrix,
                symbol,
                18,
                m_w - 1,
                2,
                1,
                (255, 255, 255),
                elapsed_ms,
                false,
            );
            draw_scrolling_text(
                matrix,
                price_str,
                2,
                m_w - 1,
                12,
                1,
                (255, 215, 0),
                elapsed_ms,
                false,
            );
            draw_scrolling_text(
                matrix,
                pct_str,
                2,
                m_w - 1,
                22,
                1,
                badge_color,
                elapsed_ms,
                false,
            );
        } else {
            draw_glcd_text(matrix, symbol, 20, 4, (255, 255, 255));
            let price_x = 20 + symbol.len() as i32 * 6 + 6;
            draw_scrolling_text(
                matrix,
                price_str,
                price_x,
                m_w - 1,
                4,
                1,
                (255, 215, 0),
                elapsed_ms,
                false,
            );
            draw_glcd_text(matrix, pct_str, 20, 18, badge_color);
        }
    }

    fn render_chart(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        history_opt: Option<&PriceHistory>,
        elapsed_ms: u128,
        lang: &str,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let tf_label = self.chart_timeframe.label();
        let header_str = format!("{} {}", symbol, tf_label);
        let header_w = header_str.len() as i32 * 6 - 1;

        if m_w < 48 {
            let min_price_x = 2 + header_w + 3;
            if min_price_x < m_w - 6 {
                draw_glcd_text(matrix, &header_str, 2, 1, (255, 255, 255));
                draw_scrolling_text(
                    matrix,
                    price_str,
                    min_price_x,
                    m_w - 1,
                    1,
                    1,
                    (255, 215, 0),
                    elapsed_ms,
                    false,
                );
            } else {
                draw_scrolling_text(
                    matrix,
                    &header_str,
                    2,
                    m_w - 1,
                    1,
                    1,
                    (255, 255, 255),
                    elapsed_ms,
                    false,
                );
            }
        } else {
            draw_glcd_text(matrix, &header_str, 2, 1, (255, 255, 255));
            let mut price_x = m_w - (price_str.len() as i32 * 6 + 2);
            let min_price_x = 2 + (symbol.len() as i32 + 4) * 6;
            if price_x < min_price_x {
                price_x = min_price_x;
            }
            draw_scrolling_text(
                matrix,
                price_str,
                price_x,
                m_w - 1,
                1,
                1,
                (255, 215, 0),
                elapsed_ms,
                false,
            );
        }

        let spark_x = 2;
        let spark_y = 11;
        let spark_w = matrix.width().saturating_sub(4);
        let spark_h = matrix.height().saturating_sub(13);

        if let Some(hist) = history_opt {
            if hist.points.len() > 1 {
                let is_up =
                    hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                let fill_color = if is_up {
                    Some((0, 35, 12))
                } else {
                    Some((40, 12, 12))
                };
                draw_sparkline(
                    matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                );
                return;
            }
        }
        draw_glcd_text(
            matrix,
            crate::core::i18n::t(lang, "loading"),
            4,
            spark_y + 4,
            (120, 120, 120),
        );
    }

    fn render_unified_vertical(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        success: bool,
        price: f64,
        change: f64,
        cached_img: Option<&image::RgbaImage>,
        history_opt: Option<&PriceHistory>,
        elapsed_ms: u128,
        lang: &str,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let tf_label = self.chart_timeframe.label();

        if m_w >= 48 {
            draw_crypto_icon(matrix, symbol, 2, 2, 16, cached_img);

            let tf_w = tf_label.len() as i32 * 6 - 1;
            let tf_x = m_w - (tf_w + 2);
            draw_glcd_text(matrix, tf_label, tf_x, 2, (140, 140, 140));

            let sym_max_x = tf_x - 3;
            draw_scrolling_text(
                matrix,
                symbol,
                20,
                sym_max_x,
                2,
                1,
                (255, 255, 255),
                elapsed_ms,
                false,
            );

            draw_scrolling_text(
                matrix,
                price_str,
                20,
                m_w - 2,
                10,
                1,
                (255, 215, 0),
                elapsed_ms,
                false,
            );

            let pct_text = if success && price > 0.0 {
                format!("{}{}", if change >= 0.0 { "^" } else { "v" }, pct_str)
            } else {
                pct_str.to_string()
            };
            draw_scrolling_text(
                matrix,
                &pct_text,
                2,
                m_w - 2,
                19,
                1,
                badge_color,
                elapsed_ms,
                false,
            );

            draw_fast_hline(matrix, 2, 28, m_w - 4, (50, 50, 50));

            let spark_x = 2;
            let spark_y = 30;
            let spark_w = matrix.width().saturating_sub(4);
            let spark_h = matrix.height().saturating_sub(32);

            if let Some(hist) = history_opt {
                if hist.points.len() > 1 {
                    let is_up =
                        hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                    let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                    let fill_color = if is_up {
                        Some((0, 35, 12))
                    } else {
                        Some((40, 12, 12))
                    };
                    draw_sparkline(
                        matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                    );
                    return;
                }
            }
            draw_glcd_text(
                matrix,
                crate::core::i18n::t(lang, "loading"),
                4,
                spark_y + (spark_h as i32 / 2) - 3,
                (120, 120, 120),
            );
        } else {
            // Narrow Tate 32px
            draw_crypto_icon(matrix, symbol, 1, 1, 8, cached_img);

            draw_scrolling_text(
                matrix,
                symbol,
                11,
                m_w - 1,
                2,
                1,
                (255, 255, 255),
                elapsed_ms,
                false,
            );
            draw_scrolling_text(
                matrix,
                price_str,
                1,
                m_w - 1,
                11,
                1,
                (255, 215, 0),
                elapsed_ms,
                false,
            );
            draw_scrolling_text(
                matrix,
                pct_str,
                1,
                m_w - 1,
                20,
                1,
                badge_color,
                elapsed_ms,
                false,
            );

            draw_fast_hline(matrix, 1, 28, m_w - 2, (50, 50, 50));

            let spark_x = 1;
            let spark_y = 30;
            let spark_w = matrix.width().saturating_sub(2);
            let spark_h = matrix.height().saturating_sub(32);

            if let Some(hist) = history_opt {
                if hist.points.len() > 1 {
                    let is_up =
                        hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                    let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                    let fill_color = if is_up {
                        Some((0, 35, 12))
                    } else {
                        Some((40, 12, 12))
                    };
                    draw_sparkline(
                        matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                    );
                    return;
                }
            }
            draw_glcd_text(
                matrix,
                "...",
                2,
                spark_y + (spark_h as i32 / 2) - 3,
                (120, 120, 120),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_unified_ultrawide_32(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        success: bool,
        price: f64,
        change: f64,
        cached_img: Option<&image::RgbaImage>,
        history_opt: Option<&PriceHistory>,
        elapsed_ms: u128,
        lang: &str,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let m_h = matrix.height() as i32;
        let tf_label = self.chart_timeframe.label();

        let div_x = ((m_w * 46) / 100).clamp(84, 116);
        let icon_y = ((m_h - 16) / 2).max(0);
        draw_crypto_icon(matrix, symbol, 2, icon_y, 16, cached_img);
        draw_fast_vline(matrix, div_x, 3, m_h - 6, (50, 50, 50));

        let tf_w = tf_label.len() as i32 * 6;
        let sym_end = (div_x - tf_w - 4).max(26);
        draw_scrolling_text(
            matrix,
            symbol,
            20,
            sym_end,
            2,
            1,
            (255, 255, 255),
            elapsed_ms,
            false,
        );
        draw_glcd_text(matrix, tf_label, div_x - tf_w - 2, 2, (130, 130, 130));

        draw_scrolling_text(
            matrix,
            price_str,
            20,
            div_x - 3,
            12,
            1,
            (255, 215, 0),
            elapsed_ms,
            false,
        );

        let pct_text = if success && price > 0.0 {
            format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
        } else {
            pct_str.to_string()
        };
        draw_scrolling_text(
            matrix,
            &pct_text,
            20,
            div_x - 3,
            22,
            1,
            badge_color,
            elapsed_ms,
            false,
        );

        let spark_x = div_x + 4;
        let spark_y = 4;
        let spark_w = (m_w - spark_x - 3).max(8) as u32;
        let spark_h = (m_h - 8).max(8) as u32;

        if let Some(hist) = history_opt {
            if hist.points.len() > 1 {
                let is_up =
                    hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                let fill_color = if is_up {
                    Some((0, 35, 12))
                } else {
                    Some((40, 12, 12))
                };
                draw_sparkline(
                    matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                );
                return;
            }
        }
        draw_glcd_text(
            matrix,
            crate::core::i18n::t(lang, "loading_chart"),
            spark_x + 4,
            spark_y + (spark_h as i32 / 2) - 3,
            (120, 120, 120),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_ultrawide_quote_32(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        success: bool,
        price: f64,
        change: f64,
        cached_img: Option<&image::RgbaImage>,
        elapsed_ms: u128,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let m_h = matrix.height() as i32;
        let icon_y = ((m_h - 16) / 2).max(0);
        draw_crypto_icon(matrix, symbol, 4, icon_y, 16, cached_img);

        draw_glcd_text(matrix, symbol, 24, 5, (255, 255, 255));
        draw_glcd_text(matrix, "24h", 24, 18, (130, 130, 130));

        let badge_text = if success && price > 0.0 {
            format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
        } else {
            pct_str.to_string()
        };
        let badge_w = badge_text.len() as i32 * 6 + 6;
        let badge_x = m_w - badge_w - 4;
        let badge_y = (m_h - 11) / 2;
        let (pill_bg, pill_border) = if !success || price <= 0.0 {
            ((28, 28, 28), (70, 70, 70))
        } else if change >= 0.0 {
            ((0, 36, 16), (0, 130, 65))
        } else {
            ((42, 10, 10), (150, 40, 40))
        };
        fill_round_rect(matrix, badge_x, badge_y, badge_w, 11, 2, pill_bg);
        draw_round_rect(matrix, badge_x, badge_y, badge_w, 11, 2, pill_border);
        draw_glcd_text(matrix, &badge_text, badge_x + 3, badge_y + 2, badge_color);

        let price_left = 24 + (symbol.len() as i32).max(3) * 6 + 8;
        let price_right = (badge_x - 6).max(price_left + 18);
        let avail_w = price_right - price_left;
        let big_w = price_str.len() as i32 * 12;
        if big_w <= avail_w && m_h >= 28 {
            let px = price_left + (avail_w - big_w) / 2;
            draw_glcd_text_scaled(matrix, price_str, px, (m_h - 14) / 2, 2, (255, 215, 0));
        } else {
            let small_w = price_str.len() as i32 * 6;
            if small_w <= avail_w {
                let px = price_left + (avail_w - small_w) / 2;
                draw_glcd_text(matrix, price_str, px, (m_h - 7) / 2, (255, 215, 0));
            } else {
                draw_scrolling_text(
                    matrix,
                    price_str,
                    price_left,
                    price_right,
                    (m_h - 7) / 2,
                    1,
                    (255, 215, 0),
                    elapsed_ms,
                    false,
                );
            }
        }
    }

    fn render_unified_wide(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        success: bool,
        price: f64,
        change: f64,
        cached_img: Option<&image::RgbaImage>,
        history_opt: Option<&PriceHistory>,
        elapsed_ms: u128,
        lang: &str,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let m_h = matrix.height() as i32;
        let tf_label = self.chart_timeframe.label();

        if crate::core::types::DisplayGeometry::is_landscape_4x3_family(m_w as u32, m_h as u32) {
            let s = (m_h / 96).max(1);
            let pad = (4 * s).max(3);
            let div_y = (m_h * 45) / 100;
            let icon_sz = if m_h >= 72 { 16 * s } else { 12 };
            draw_crypto_icon(matrix, symbol, pad, pad, icon_sz, cached_img);

            let badge_text = if success && price > 0.0 {
                format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
            } else {
                pct_str.to_string()
            };
            let badge_w = (badge_text.len() as i32 * 6 + 6) * s;
            let badge_h = 10 * s;
            let badge_x = (m_w - pad - badge_w).max(pad + icon_sz + 8);
            let (pill_bg, pill_border) = if !success || price <= 0.0 {
                ((28, 28, 28), (70, 70, 70))
            } else if change >= 0.0 {
                ((0, 38, 14), (0, 130, 50))
            } else {
                ((42, 10, 10), (150, 40, 40))
            };
            fill_round_rect(matrix, badge_x, pad, badge_w, badge_h, 2 * s, pill_bg);
            draw_round_rect(matrix, badge_x, pad, badge_w, badge_h, 2 * s, pill_border);
            draw_glcd_text_scaled(
                matrix,
                &badge_text,
                badge_x + 3 * s,
                pad + 2 * s,
                s,
                badge_color,
            );

            let x_sym = pad + icon_sz + 4 * s;
            draw_scrolling_text(
                matrix,
                symbol,
                x_sym,
                (badge_x - 3 * s).max(x_sym + 12),
                pad + s,
                s,
                (255, 255, 255),
                elapsed_ms,
                false,
            );

            let tf_w = tf_label.len() as i32 * 6 * s;
            let price_max_x = (m_w - pad - tf_w - 4 * s).max(pad + 24);
            let price_y = if m_h >= 72 {
                pad + icon_sz + 4 * s
            } else {
                div_y - 9
            };
            let big_scale = 2 * s;
            if m_h >= 84 && price_str.len() as i32 * 6 * big_scale <= (price_max_x - pad) {
                draw_glcd_text_scaled(
                    matrix,
                    price_str,
                    pad,
                    (div_y - 15 * s).max(pad + icon_sz + 2 * s),
                    big_scale,
                    (255, 215, 0),
                );
            } else {
                draw_scrolling_text(
                    matrix,
                    price_str,
                    pad,
                    price_max_x,
                    price_y,
                    s,
                    (255, 215, 0),
                    elapsed_ms,
                    false,
                );
            }
            draw_glcd_text_scaled(
                matrix,
                tf_label,
                m_w - pad - tf_w,
                (div_y - 9 * s).max(price_y),
                s,
                (140, 140, 140),
            );

            draw_fast_hline(matrix, pad, div_y, (m_w - 2 * pad).max(4), (50, 50, 60));

            let spark_x = pad;
            let spark_y = div_y + 3 * s;
            let spark_w = (m_w - 2 * pad).max(8) as u32;
            let spark_h = (m_h - spark_y - pad).max(8) as u32;
            if let Some(hist) = history_opt {
                if hist.points.len() > 1 {
                    let is_up =
                        hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                    let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                    let fill_color = if is_up {
                        Some((0, 35, 12))
                    } else {
                        Some((40, 12, 12))
                    };
                    draw_sparkline(
                        matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                    );
                    return;
                }
            }
            draw_glcd_text_scaled(
                matrix,
                crate::core::i18n::t(lang, "loading_chart"),
                spark_x + 2 * s,
                spark_y + (spark_h as i32 / 2) - 4 * s,
                s,
                (120, 120, 120),
            );
            return;
        }

        draw_crypto_icon(matrix, symbol, 4, 4, 16, cached_img);

        let div_x = if m_w >= 320 {
            ((m_w * 26) / 100).clamp(72, 112)
        } else {
            58
        };
        draw_fast_vline(matrix, div_x, 4, m_h - 8, (50, 50, 50));

        draw_scrolling_text(
            matrix,
            symbol,
            24,
            div_x - 2,
            4,
            1,
            (255, 255, 255),
            elapsed_ms,
            false,
        );
        draw_glcd_text(matrix, tf_label, 24, 13, (140, 140, 140));
        draw_scrolling_text(
            matrix,
            price_str,
            4,
            div_x - 2,
            24,
            1,
            (255, 215, 0),
            elapsed_ms,
            false,
        );

        let pct_text = if success && price > 0.0 {
            format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
        } else {
            pct_str.to_string()
        };
        draw_scrolling_text(
            matrix,
            &pct_text,
            4,
            div_x - 2,
            35,
            1,
            badge_color,
            elapsed_ms,
            false,
        );

        let spark_x = div_x + 4;
        let spark_y = 6;
        let spark_w = matrix.width().saturating_sub((div_x + 8) as u32);
        let spark_h = matrix.height().saturating_sub(12);

        if let Some(hist) = history_opt {
            if hist.points.len() > 1 {
                let is_up =
                    hist.points.last().unwrap_or(&0.0) >= hist.points.first().unwrap_or(&0.0);
                let line_color = if is_up { (0, 255, 120) } else { (255, 60, 60) };
                let fill_color = if is_up {
                    Some((0, 35, 12))
                } else {
                    Some((40, 12, 12))
                };
                draw_sparkline(
                    matrix, hist, spark_x, spark_y, spark_w, spark_h, line_color, fill_color,
                );
                return;
            }
        }
        draw_glcd_text(
            matrix,
            crate::core::i18n::t(lang, "loading_chart"),
            spark_x + 4,
            spark_y + (spark_h as i32 / 2) - 3,
            (120, 120, 120),
        );
    }

    fn render_fullscreen_quote(
        &self,
        matrix: &mut dyn IDrawingSurface,
        symbol: &str,
        price_str: &str,
        pct_str: &str,
        badge_color: (u8, u8, u8),
        success: bool,
        price: f64,
        change: f64,
        cached_img: Option<&image::RgbaImage>,
        elapsed_ms: u128,
    ) {
        matrix.clear();
        let m_w = matrix.width() as i32;
        let m_h = matrix.height() as i32;

        if m_w <= 64 {
            let icon_size = if m_w >= 48 { 16 } else { 8 };
            let icon_x = (m_w - icon_size) / 2;
            let price_len = price_str.len() as i32;
            let use_big_price = m_w >= 64 && price_len * 12 <= m_w - 4;

            let total_h = if use_big_price {
                icon_size + 3 + 8 + 4 + 16 + 4 + 9
            } else {
                icon_size + 4 + 8 + 4 + 8 + 4 + 9
            };
            let start_y = if m_h > total_h {
                (m_h - total_h) / 2
            } else {
                2
            };
            let icon_y = start_y;

            draw_crypto_icon(matrix, symbol, icon_x, icon_y, icon_size, cached_img);

            let sym_y = icon_y + icon_size + if use_big_price { 3 } else { 4 };
            draw_scrolling_text(
                matrix,
                symbol,
                2,
                m_w - 2,
                sym_y,
                1,
                (255, 255, 255),
                elapsed_ms,
                true,
            );

            let mut price_y = sym_y + 8 + 4;
            if use_big_price {
                let px = (m_w - price_len * 12) / 2;
                draw_glcd_text_scaled(matrix, price_str, px, price_y, 2, (255, 215, 0));
                price_y += 16 + 4;
            } else {
                draw_scrolling_text(
                    matrix,
                    price_str,
                    2,
                    m_w - 2,
                    price_y,
                    1,
                    (255, 215, 0),
                    elapsed_ms,
                    true,
                );
                price_y += 8 + 4;
            }

            let arrow_len = if success && price > 0.0 { 2 } else { 0 };
            let pct_len = pct_str.len() as i32 + arrow_len;
            let pct_w = pct_len * 6;
            let mut pct_x = (m_w - pct_w) / 2;
            if pct_x < 2 {
                pct_x = 2;
            }
            let mut pct_y = price_y;
            if pct_y > m_h - 10 {
                pct_y = m_h - 10;
            }

            let pill_bg = if change >= 0.0 {
                (0, 35, 12)
            } else {
                (45, 10, 10)
            };
            let pill_border = if change >= 0.0 {
                (0, 80, 25)
            } else {
                (90, 20, 20)
            };
            fill_round_rect(matrix, pct_x - 3, pct_y - 1, pct_w + 6, 10, 2, pill_bg);
            draw_round_rect(matrix, pct_x - 3, pct_y - 1, pct_w + 6, 10, 2, pill_border);

            let badge_text = if success && price > 0.0 {
                format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
            } else {
                pct_str.to_string()
            };
            draw_glcd_text(matrix, &badge_text, pct_x, pct_y, badge_color);
        } else {
            // Widescreen display without chart (128x64, 256x64)
            let mut icon_x = (m_w / 4) - 16;
            if icon_x < 4 {
                icon_x = 4;
            }
            let mut icon_y = (m_h - 32) / 2;
            if icon_y < 2 {
                icon_y = 2;
            }

            draw_crypto_icon(matrix, symbol, icon_x, icon_y, 32, cached_img);

            draw_fast_vline(matrix, m_w / 2 - 2, 8, m_h - 16, (40, 40, 40));

            let text_x = m_w / 2 + 8;
            let total_h = 16 + 4 + 16 + 4 + 10;
            let start_y = if m_h > total_h {
                (m_h - total_h) / 2
            } else {
                4
            };

            draw_scrolling_text(
                matrix,
                symbol,
                text_x,
                m_w - 2,
                start_y,
                2,
                (255, 255, 255),
                elapsed_ms,
                false,
            );
            draw_scrolling_text(
                matrix,
                price_str,
                text_x,
                m_w - 2,
                start_y + 19,
                2,
                (255, 215, 0),
                elapsed_ms,
                false,
            );

            let pct_y = start_y + 38;
            let arrow_len = if success && price > 0.0 { 2 } else { 0 };
            let pct_len = pct_str.len() as i32 + arrow_len;
            let pct_w = pct_len * 6;

            let pill_bg = if change >= 0.0 {
                (0, 35, 12)
            } else {
                (45, 10, 10)
            };
            let pill_border = if change >= 0.0 {
                (0, 80, 25)
            } else {
                (90, 20, 20)
            };
            fill_round_rect(matrix, text_x - 2, pct_y - 1, pct_w + 4, 10, 2, pill_bg);
            draw_round_rect(matrix, text_x - 2, pct_y - 1, pct_w + 4, 10, 2, pill_border);

            let badge_text = if success && price > 0.0 {
                format!("{} {}", if change >= 0.0 { "^" } else { "v" }, pct_str)
            } else {
                pct_str.to_string()
            };
            draw_glcd_text(matrix, &badge_text, text_x, pct_y, badge_color);
            draw_glcd_text(matrix, "24h", text_x + pct_w + 6, pct_y, (140, 140, 140));
        }
    }
} // End of impl CryptoEngine

fn draw_crypto_icon(
    matrix: &mut dyn IDrawingSurface,
    symbol: &str,
    icon_x: i32,
    icon_y: i32,
    size: i32,
    cached_img: Option<&image::RgbaImage>,
) {
    if let Some(img) = cached_img {
        let img_w = img.width() as i32;
        let img_h = img.height() as i32;
        for y in 0..size {
            for x in 0..size {
                let src_x = ((x * img_w) / size).min(img_w - 1) as u32;
                let src_y = ((y * img_h) / size).min(img_h - 1) as u32;
                let p = img.get_pixel(src_x, src_y);
                if p[3] > 64 {
                    matrix.set_pixel(icon_x + x, icon_y + y, p[0], p[1], p[2]);
                }
            }
        }
    } else {
        let icon = match symbol {
            "BTC" => &crate::engines::icons::ICON_BTC,
            "ETH" => &crate::engines::icons::ICON_ETH,
            "SOL" => &crate::engines::icons::ICON_SOL,
            _ => &crate::engines::icons::ICON_BTC,
        };
        let color = crate::engines::icons::get_crypto_color(symbol);
        let scale = (size / 8).max(1);
        crate::engines::icons::draw_icon(matrix, icon, icon_x, icon_y, scale, color);
    }
}

#[inline]
fn draw_glcd_text(
    matrix: &mut dyn IDrawingSurface,
    text: &str,
    x: i32,
    y: i32,
    color: (u8, u8, u8),
) {
    let w = matrix.width() as i32;
    let h = matrix.height() as i32;
    draw_text_clipped(matrix, text, x, y, 0, w, 0, h, color);
}

#[inline]
fn draw_glcd_text_scaled(
    matrix: &mut dyn IDrawingSurface,
    text: &str,
    x: i32,
    y: i32,
    scale: i32,
    color: (u8, u8, u8),
) {
    let w = matrix.width() as i32;
    let h = matrix.height() as i32;
    draw_text_scaled(matrix, text, x, y, 0, w, 0, h, scale, color);
}

impl Engine for CryptoEngine {
    fn initialize(
        &mut self,
        _context: &mut EngineContext,
        config: &dyn EngineConfig,
    ) -> Result<(), EngineError> {
        self.apply_config(config);
        Ok(())
    }

    fn on_config_changed(&mut self, config: &dyn EngineConfig) {
        self.apply_config(config);
    }

    fn activate(&mut self) {
        self.current_index = 0;
        self.current_page = CryptoPage::Info;
        self.symbols_shown_this_cycle = 0;
        self.last_page_switch = Instant::now();
        self.symbol_start_time = Instant::now();
        self.last_rendered_symbol.clear();
        self.last_rendered_page = CryptoPage::Info;
    }

    fn deactivate(&mut self) {
        self.is_fetching.store(false, Ordering::SeqCst);
    }

    fn update(&mut self, context: &mut EngineContext) {
        let width = context.surface.width();
        let height = context.surface.height();
        self.advance_page_if_due(width, height);
    }

    fn self_paced(&self) -> bool {
        true
    }

    fn is_finished(&self) -> bool {
        self.symbols.is_empty() || self.symbols_shown_this_cycle >= self.symbols.len()
    }

    fn is_realtime(&self) -> bool {
        true
    }

    fn render(&mut self, context: &mut EngineContext) {
        if self.symbols.is_empty() {
            return;
        }

        let sys_lang = context.config.get_sys_string("language", "en");
        let lang = if sys_lang.is_empty() {
            "en"
        } else {
            sys_lang.as_str()
        };

        let width = context.surface.width();
        let height = context.surface.height();
        self.advance_page_if_due(width, height);

        let matrix = &mut *context.surface;
        let width = matrix.width();
        let height = matrix.height();

        let symbol = self.symbols[self.current_index % self.symbols.len()].clone();
        let page_changed = self.current_page != self.last_rendered_page;
        let symbol_changed = symbol != self.last_rendered_symbol;
        if symbol_changed || page_changed {
            self.symbol_start_time = Instant::now();
            self.last_rendered_symbol = symbol.clone();
            self.last_rendered_page = self.current_page;
        }
        let elapsed_ms = self.symbol_start_time.elapsed().as_millis();

        let (price, change, success, history_opt, loaded_icon) = self.poll_market_state(
            &symbol,
            self.cache_ttl_min as u64,
            self.chart_timeframe,
            self.show_chart,
            16,
        );

        let price_str = self.format_price_localized(success, price, lang);
        let pct_str = if !success || price <= 0.0 {
            "--".to_string()
        } else {
            format!("{}{:.2}%", if change >= 0.0 { "+" } else { "" }, change)
        };
        let badge_color = if !success || price <= 0.0 {
            (150, 150, 150)
        } else if change >= 0.0 {
            (0, 255, 120)
        } else {
            (255, 60, 60)
        };

        if !self.show_chart {
            if height >= 64 {
                self.render_fullscreen_quote(
                    matrix,
                    &symbol,
                    &price_str,
                    &pct_str,
                    badge_color,
                    success,
                    price,
                    change,
                    loaded_icon.as_ref(),
                    elapsed_ms,
                );
            } else if Self::is_unified_ultrawide_32(width, height) {
                self.render_ultrawide_quote_32(
                    matrix,
                    &symbol,
                    &price_str,
                    &pct_str,
                    badge_color,
                    success,
                    price,
                    change,
                    loaded_icon.as_ref(),
                    elapsed_ms,
                );
            } else {
                self.render_quote(
                    matrix,
                    &symbol,
                    &price_str,
                    &pct_str,
                    badge_color,
                    loaded_icon.as_ref(),
                    elapsed_ms,
                );
            }
        } else if height >= 64 {
            if width <= 64 {
                self.render_unified_vertical(
                    matrix,
                    &symbol,
                    &price_str,
                    &pct_str,
                    badge_color,
                    success,
                    price,
                    change,
                    loaded_icon.as_ref(),
                    history_opt.as_ref(),
                    elapsed_ms,
                    lang,
                );
            } else {
                self.render_unified_wide(
                    matrix,
                    &symbol,
                    &price_str,
                    &pct_str,
                    badge_color,
                    success,
                    price,
                    change,
                    loaded_icon.as_ref(),
                    history_opt.as_ref(),
                    elapsed_ms,
                    lang,
                );
            }
        } else if Self::is_unified_ultrawide_32(width, height) {
            self.render_unified_ultrawide_32(
                matrix,
                &symbol,
                &price_str,
                &pct_str,
                badge_color,
                success,
                price,
                change,
                loaded_icon.as_ref(),
                history_opt.as_ref(),
                elapsed_ms,
                lang,
            );
        } else if self.current_page == CryptoPage::Info {
            self.render_quote(
                matrix,
                &symbol,
                &price_str,
                &pct_str,
                badge_color,
                loaded_icon.as_ref(),
                elapsed_ms,
            );
        } else {
            self.render_chart(
                matrix,
                &symbol,
                &price_str,
                history_opt.as_ref(),
                elapsed_ms,
                lang,
            );
        }
    }
}

#[distributed_slice(crate::core::registry::ENGINES)]
fn register_crypto_engine() -> EngineDescriptor {
    EngineDescriptor {
        metadata: EngineMetadata {
            id: "crypto",
            name: "CryptoEngine",
            category: "finance",
            version: crate::core::build_info::VERSION,
        },
        capabilities: Capabilities::default(),
        requirements: Requirements::default(),
        available: true,
        unavailable_reason: None,
        schema: ConfigSchema {
            fields: vec![
                crate::core::engine_contract::ConfigField {
                    id: "symbols",
                    field_type: crate::core::engine_contract::ConfigType::String,
                    label: "Symbols",
                    description: "Comma-separated crypto symbols (e.g. BTC,ETH)",
                    default_value: "BTC,ETH",
                    validation_policy: crate::core::engine_contract::ValidationPolicy::Accept,
                    ..Default::default()
                },
                crate::core::engine_contract::ConfigField {
                    id: "show_chart",
                    field_type: crate::core::engine_contract::ConfigType::Boolean,
                    label: "Show Chart",
                    description: "Display historical price sparkline chart screen",
                    default_value: "true",
                    validation_policy: crate::core::engine_contract::ValidationPolicy::Accept,
                    ..Default::default()
                },
                crate::core::engine_contract::ConfigField {
                    id: "chart_timeframe",
                    field_type: crate::core::engine_contract::ConfigType::Options,
                    label: "Chart Timeframe",
                    description: "Timeframe for historical price chart",
                    default_value: "daily",
                    options: Some(vec![
                        crate::core::engine_contract::ConfigOption {
                            label: "1 Hour",
                            value: "hourly",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "1 Day",
                            value: "daily",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "1 Week",
                            value: "weekly",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "1 Month",
                            value: "monthly",
                        },
                    ]),
                    validation_policy:
                        crate::core::engine_contract::ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                crate::core::engine_contract::ConfigField {
                    id: "page_seconds",
                    field_type: crate::core::engine_contract::ConfigType::Integer,
                    label: "Page Seconds",
                    description: "Seconds to dwell on each page before cycling",
                    default_value: "5",
                    min_val: Some("3"),
                    max_val: Some("30"),
                    validation_policy: crate::core::engine_contract::ValidationPolicy::Clamp,
                    ..Default::default()
                },
                crate::core::engine_contract::ConfigField {
                    id: "currency",
                    field_type: crate::core::engine_contract::ConfigType::Options,
                    label: "Currency",
                    description: "Fiat currency for quotes (USD, EUR, GBP, JPY)",
                    default_value: "USD",
                    options: Some(vec![
                        crate::core::engine_contract::ConfigOption {
                            label: "USD ($)",
                            value: "USD",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "EUR (€)",
                            value: "EUR",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "GBP (£)",
                            value: "GBP",
                        },
                        crate::core::engine_contract::ConfigOption {
                            label: "JPY (¥)",
                            value: "JPY",
                        },
                    ]),
                    validation_policy:
                        crate::core::engine_contract::ValidationPolicy::FallbackDefault,
                    ..Default::default()
                },
                crate::core::engine_contract::ConfigField {
                    id: "cache_ttl_min",
                    field_type: crate::core::engine_contract::ConfigType::Integer,
                    label: "Cache TTL (min)",
                    description: "Minutes to cache quote price",
                    default_value: "1",
                    min_val: Some("1"),
                    max_val: Some("60"),
                    validation_policy: crate::core::engine_contract::ValidationPolicy::Clamp,
                    ..Default::default()
                },
            ],
        },
        factory: || -> Box<dyn crate::core::engine_contract::Engine> {
            let mut engine = crate::engines::crypto::CryptoEngine::new(64, 32);
            engine.add_provider(Box::new(crate::api::coingecko::CoinGeckoProvider));
            engine.add_provider(Box::new(crate::api::binance::BinanceProvider));
            Box::new(engine)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::matrix::MockSurface;

    #[test]
    fn test_crypto_price_formatting() {
        let mut engine = CryptoEngine::new(64, 32);
        engine.currency = "USD".to_string();
        assert_eq!(engine.format_price(false, 0.0), "Loading...");
        assert_eq!(engine.format_price(true, 65432.1), "$65432");
        assert_eq!(engine.format_price(true, 123.456), "$123.46");
        assert_eq!(engine.format_price(true, 0.0456), "$0.0456");
        assert_eq!(engine.format_price(true, 0.000123), "$0.000123");

        engine.currency = "EUR".to_string();
        assert_eq!(engine.format_price(true, 2500.0), "E2500");
        engine.currency = "GBP".to_string();
        assert_eq!(engine.format_price(true, 2500.0), "L2500");
        engine.currency = "JPY".to_string();
        assert_eq!(engine.format_price(true, 2500.0), "Y2500");
    }

    #[test]
    fn test_crypto_render_horizontal_64x32() {
        let mut engine = CryptoEngine::new(64, 32);
        engine.symbols = vec!["BTC".to_string()];
        engine.cache.insert(
            "BTC".to_string(),
            CachedQuote {
                price: 90000.0,
                change_24h: 3.5,
                last_fetch: Instant::now(),
                has_data: true,
                image_url: None,
            },
        );

        let _tmp_dir = tempfile::tempdir().unwrap();
        let config = crate::core::config::Config::new(_tmp_dir.path().join("config.json"));
        let mut matrix = MockSurface::new(64, 32);
        let mut context = EngineContext {
            surface: &mut matrix,
            config: &config,
        };

        // Quote mode
        engine.show_chart = false;
        engine.render(&mut context);

        // Chart mode
        engine.show_chart = true;
        engine.current_page = CryptoPage::Chart;
        engine.render(&mut context);
    }

    #[test]
    fn test_crypto_render_vertical_tate_32x64() {
        let mut engine = CryptoEngine::new(32, 64);
        engine.symbols = vec!["ETH".to_string()];
        engine.cache.insert(
            "ETH".to_string(),
            CachedQuote {
                price: 3200.0,
                change_24h: -1.25,
                last_fetch: Instant::now(),
                has_data: true,
                image_url: None,
            },
        );

        let _tmp_dir = tempfile::tempdir().unwrap();
        let config = crate::core::config::Config::new(_tmp_dir.path().join("config.json"));
        let mut matrix = MockSurface::new(32, 64);
        let mut context = EngineContext {
            surface: &mut matrix,
            config: &config,
        };

        // Unified vertical with chart
        engine.show_chart = true;
        engine.render(&mut context);

        // Fullscreen quote without chart
        engine.show_chart = false;
        engine.render(&mut context);
    }

    #[test]
    fn test_crypto_render_square_and_wide() {
        let mut engine = CryptoEngine::new(64, 64);
        engine.symbols = vec!["SOL".to_string()];
        engine.cache.insert(
            "SOL".to_string(),
            CachedQuote {
                price: 185.5,
                change_24h: 8.2,
                last_fetch: Instant::now(),
                has_data: true,
                image_url: None,
            },
        );

        let _tmp_dir = tempfile::tempdir().unwrap();
        let config = crate::core::config::Config::new(_tmp_dir.path().join("config.json"));

        // 64x64 Square
        let mut matrix_square = MockSurface::new(64, 64);
        let mut ctx_square = EngineContext {
            surface: &mut matrix_square,
            config: &config,
        };
        engine.show_chart = true;
        engine.render(&mut ctx_square);
        engine.show_chart = false;
        engine.render(&mut ctx_square);

        // 128x64 Wide
        let mut matrix_wide = MockSurface::new(128, 64);
        let mut ctx_wide = EngineContext {
            surface: &mut matrix_wide,
            config: &config,
        };
        engine.show_chart = true;
        engine.render(&mut ctx_wide);
        engine.show_chart = false;
        engine.render(&mut ctx_wide);
    }

    #[test]
    fn test_crypto_overflow_scrolling() {
        let mut engine = CryptoEngine::new(32, 64);
        engine.symbols = vec!["DOGECOIN".to_string()];
        engine.cache.insert(
            "DOGECOIN".to_string(),
            CachedQuote {
                price: 123456.78,
                change_24h: 12.34,
                last_fetch: Instant::now(),
                has_data: true,
                image_url: None,
            },
        );

        let _tmp_dir = tempfile::tempdir().unwrap();
        let config = crate::core::config::Config::new(_tmp_dir.path().join("config.json"));
        let mut matrix = MockSurface::new(32, 64);
        let mut context = EngineContext {
            surface: &mut matrix,
            config: &config,
        };

        // Render at t=0 (during pause)
        engine.render(&mut context);
        assert!(engine.is_realtime());

        // Fast-forward symbol_start_time by 2000ms (scrolling active)
        engine.symbol_start_time = Instant::now() - Duration::from_millis(2000);
        engine.render(&mut context);
    }

    #[test]
    fn test_crypto_self_paced_full_cycle_over_six_symbols() {
        let mut engine = CryptoEngine::new(128, 64);
        engine.symbols = vec![
            "BTC".into(),
            "ETH".into(),
            "SOL".into(),
            "ADA".into(),
            "DOT".into(),
            "XRP".into(),
            "DOGE".into(),
            "AVAX".into(),
        ];
        engine.page_seconds = 5;
        engine.show_chart = false;
        engine.activate();

        assert!(engine.self_paced());
        assert!(!engine.is_finished());

        let _tmp_dir = tempfile::tempdir().unwrap();
        let config = crate::core::config::Config::new(_tmp_dir.path().join("config.json"));
        let mut matrix = MockSurface::new(128, 64);
        let mut context = EngineContext {
            surface: &mut matrix,
            config: &config,
        };

        for idx in 0..8 {
            assert_eq!(engine.current_index, idx);
            assert!(!engine.is_finished());
            engine.last_page_switch = Instant::now() - Duration::from_secs(6);
            engine.update(&mut context);
        }

        assert!(engine.is_finished());

        // Re-activating resets the cycle back to index 0
        engine.activate();
        assert_eq!(engine.current_index, 0);
        assert!(!engine.is_finished());
    }

    #[test]
    fn test_crypto_128x32_and_256x64_zero_regression() {
        fn fnv1a(s: &MockSurface) -> u64 {
            let mut h: u64 = 0xcbf29ce484222325;
            for &b in s.canvas.as_raw() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h
        }

        let hist = PriceHistory {
            points: vec![91000.0, 92400.0, 91800.0, 94500.0, 96200.0, 98450.0],
            min: 91000.0,
            max: 98450.0,
        };
        let engine = CryptoEngine::new(128, 32);

        let mut s128_q = MockSurface::new(128, 32);
        engine.render_quote(
            &mut s128_q,
            "BTC",
            "$98450",
            "+3.42%",
            (0, 255, 120),
            None,
            0,
        );

        let mut s128_c = MockSurface::new(128, 32);
        engine.render_chart(&mut s128_c, "BTC", "$98450", Some(&hist), 0, "en");

        let mut s256_u = MockSurface::new(256, 64);
        engine.render_unified_wide(
            &mut s256_u,
            "BTC",
            "$98450",
            "+3.42%",
            (0, 255, 120),
            true,
            98450.0,
            3.42,
            None,
            Some(&hist),
            0,
            "en",
        );

        let mut s256_fs = MockSurface::new(256, 64);
        engine.render_fullscreen_quote(
            &mut s256_fs,
            "BTC",
            "$98450",
            "+3.42%",
            (0, 255, 120),
            true,
            98450.0,
            3.42,
            None,
            0,
        );

        assert_eq!(fnv1a(&s128_q), 0xa86d4120ac8b6e0d);
        assert_eq!(fnv1a(&s128_c), 0x78c9f18f0cbde2db);
        assert_eq!(fnv1a(&s256_u), 0x545a059cc040040c);
        assert_eq!(fnv1a(&s256_fs), 0xc5165d47097bdf49);

        // Verify custom 192x32 renders both quote on left AND sparkline chart on right
        let mut s192 = MockSurface::new(192, 32);
        engine.render_unified_ultrawide_32(
            &mut s192,
            "BTC",
            "$98450",
            "+3.42%",
            (0, 255, 120),
            true,
            98450.0,
            3.42,
            None,
            Some(&hist),
            0,
            "en",
        );
        let mut left_lit = 0usize;
        let mut right_lit = 0usize;
        for y in 0..32 {
            for x in 0..88 {
                let p = s192.canvas.get_pixel(x, y);
                if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                    left_lit += 1;
                }
            }
            for x in 92..192 {
                let p = s192.canvas.get_pixel(x, y);
                if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                    right_lit += 1;
                }
            }
        }
        assert!(left_lit > 60, "expected left quote pane lit on 192x32");
        assert!(
            right_lit > 80,
            "expected right sparkline pane lit on 192x32"
        );

        let mut s192_nochart = MockSurface::new(192, 32);
        engine.render_ultrawide_quote_32(
            &mut s192_nochart,
            "BTC",
            "$98450",
            "+3.42%",
            (0, 255, 120),
            true,
            98450.0,
            3.42,
            None,
            0,
        );
        let mut badge_lit = 0usize;
        for y in 0..32 {
            for x in 120..192 {
                let p = s192_nochart.canvas.get_pixel(x, y);
                if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                    badge_lit += 1;
                }
            }
        }
        assert!(
            badge_lit > 40,
            "expected right pill badge lit on 192x32 quote"
        );

        // Verify 4:3 aspect ratio & multiples (128x96 and 256x192) populate full-width top quote + bottom sparkline
        for &(w43, h43) in &[(128u32, 96u32), (256, 192)] {
            let mut s43 = MockSurface::new(w43, h43);
            engine.render_unified_wide(
                &mut s43,
                "BTC",
                "$98450",
                "+3.42%",
                (0, 255, 120),
                true,
                98450.0,
                3.42,
                None,
                Some(&hist),
                0,
                "en",
            );
            let mut top_lit = 0usize;
            let mut bot_left_lit = 0usize;
            let mut bot_right_lit = 0usize;
            let split_y = (h43 * 45) / 100;
            for y in 0..split_y {
                for x in 0..w43 {
                    let p = s43.canvas.get_pixel(x, y);
                    if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                        top_lit += 1;
                    }
                }
            }
            for y in (split_y + 4)..h43 {
                for x in 0..(w43 / 2) {
                    let p = s43.canvas.get_pixel(x, y);
                    if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                        bot_left_lit += 1;
                    }
                }
                for x in (w43 / 2)..w43 {
                    let p = s43.canvas.get_pixel(x, y);
                    if p[0] > 0 || p[1] > 0 || p[2] > 0 {
                        bot_right_lit += 1;
                    }
                }
            }
            assert!(top_lit > 80);
            assert!(bot_left_lit > 50 && bot_right_lit > 50);
        }
    }
}
