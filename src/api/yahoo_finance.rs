use crate::api::{PriceHistory, StockProvider, Timeframe};
use tracing::info;

pub struct YahooFinanceProvider;

impl StockProvider for YahooFinanceProvider {
    fn fetch_quote(&self, symbol: &str) -> Option<(f64, f64, Option<String>)> {
        let client = crate::core::memory::fast_http_client();

        let urls = [
            format!(
                "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval=1d&range=1d",
                symbol
            ),
            format!(
                "https://query2.finance.yahoo.com/v8/finance/chart/{}?interval=1d&range=1d",
                symbol
            ),
        ];

        for url in urls {
            if let Ok(res) = client.get(&url).send() {
                let status = res.status();
                if status.is_success() {
                    if let Ok(json) = res.json::<serde_json::Value>() {
                        if let Some((price, change)) = Self::parse(&json) {
                            info!(
                                "[Yahoo] Quote for {}: ${:.2} ({:.2}%)",
                                symbol, price, change
                            );
                            let is_crypto = Self::is_crypto_instrument(&json);
                            let img_url = Self::build_logo_url(symbol, is_crypto);
                            return Some((price, change, img_url));
                        }
                    }
                } else {
                    tracing::warn!("[Yahoo] HTTP {} for {}", status.as_u16(), symbol);
                    if status.as_u16() == 404 {
                        break;
                    }
                }
            } else {
                tracing::warn!("[Yahoo] Request failed for {} (network/DNS/TLS?)", symbol);
            }
        }

        None
    }

    fn fetch_history(&self, symbol: &str, tf: Timeframe) -> Option<PriceHistory> {
        let client = crate::core::memory::fast_http_client();

        let (range, interval) = match tf {
            Timeframe::Hourly => ("1d", "2m"),
            Timeframe::Daily => ("1d", "5m"),
            Timeframe::Weekly => ("5d", "15m"),
            Timeframe::Monthly => ("1mo", "1d"),
        };

        let urls = [
            format!(
                "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval={}&range={}",
                symbol, interval, range
            ),
            format!(
                "https://query2.finance.yahoo.com/v8/finance/chart/{}?interval={}&range={}",
                symbol, interval, range
            ),
        ];

        for url in urls {
            if let Ok(res) = client.get(&url).send() {
                let status = res.status();
                if status.is_success() {
                    if let Ok(json) = res.json::<serde_json::Value>() {
                        if let Some(hist) = Self::parse_chart(&json) {
                            info!(
                                "[Yahoo] Fetched {} history points for {} ({:?})",
                                hist.points.len(),
                                symbol,
                                tf
                            );
                            return Some(hist);
                        }
                    }
                } else {
                    tracing::warn!("[Yahoo] History HTTP {} for {}", status.as_u16(), symbol);
                    if status.as_u16() == 404 {
                        break;
                    }
                }
            }
        }

        None
    }
}

impl YahooFinanceProvider {
    pub fn is_crypto_instrument(json: &serde_json::Value) -> bool {
        json["chart"]["result"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|res| res["meta"]["instrumentType"].as_str())
            .is_some_and(|t| t.eq_ignore_ascii_case("CRYPTOCURRENCY"))
    }

    pub fn build_logo_url(symbol: &str, is_crypto: bool) -> Option<String> {
        let clean = symbol.trim();
        if is_crypto
            || clean.is_empty()
            || clean.contains('-')
            || clean.contains('^')
            || clean.contains('=')
            || clean.contains('.')
        {
            return None;
        }
        Some(format!(
            "https://financialmodelingprep.com/image-stock/{}.png",
            clean.to_uppercase()
        ))
    }

    pub fn parse(json: &serde_json::Value) -> Option<(f64, f64)> {
        if let Some(arr) = json["chart"]["result"].as_array() {
            if let Some(result) = arr.first() {
                let meta = &result["meta"];
                let price = meta["regularMarketPrice"].as_f64().unwrap_or(0.0);

                let prev_close = meta["previousClose"]
                    .as_f64()
                    .or_else(|| meta["chartPreviousClose"].as_f64())
                    .unwrap_or(price);

                if price > 0.0 {
                    let change = if prev_close > 0.0 {
                        ((price - prev_close) / prev_close) * 100.0
                    } else {
                        0.0
                    };
                    return Some((price, change));
                }
            }
        }
        None
    }

    pub fn parse_chart(json: &serde_json::Value) -> Option<PriceHistory> {
        if let Some(result) = json["chart"]["result"]
            .as_array()
            .and_then(|arr| arr.first())
        {
            if let Some(close_arr) = result["indicators"]["quote"]
                .as_array()
                .and_then(|q| q.first())
                .and_then(|q0| q0["close"].as_array())
            {
                let mut raw_points = Vec::with_capacity(close_arr.len());
                for val in close_arr {
                    if let Some(p) = val.as_f64() {
                        if p.is_finite() && p > 0.0 {
                            raw_points.push(p);
                        }
                    }
                }
                return PriceHistory::from_raw(&raw_points);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parse_yahoo() {
        let payload = json!({
            "chart": {
                "result": [{
                    "meta": {
                        "instrumentType": "EQUITY",
                        "regularMarketPrice": 150.25,
                        "previousClose": 148.00
                    }
                }]
            }
        });
        let (price, change) = YahooFinanceProvider::parse(&payload).unwrap();
        assert_eq!(price, 150.25);
        assert!((change - 1.52).abs() < 0.01);
        assert!(!YahooFinanceProvider::is_crypto_instrument(&payload));
        assert_eq!(
            YahooFinanceProvider::build_logo_url("AAPL", false).as_deref(),
            Some("https://financialmodelingprep.com/image-stock/AAPL.png")
        );
    }

    #[test]
    fn test_yahoo_crypto_instrument_skips_stock_logo() {
        let payload = json!({
            "chart": {
                "result": [{
                    "meta": {
                        "instrumentType": "CRYPTOCURRENCY",
                        "regularMarketPrice": 0.85,
                        "previousClose": 0.80
                    }
                }]
            }
        });
        assert!(YahooFinanceProvider::is_crypto_instrument(&payload));
        assert_eq!(YahooFinanceProvider::build_logo_url("XNO-USD", true), None);
        assert_eq!(YahooFinanceProvider::build_logo_url("XNO-USD", false), None);
        assert_eq!(YahooFinanceProvider::build_logo_url("^GSPC", false), None);
        assert_eq!(
            YahooFinanceProvider::build_logo_url("EURUSD=X", false),
            None
        );
        assert_eq!(YahooFinanceProvider::build_logo_url("MC.PA", false), None);
        assert_eq!(YahooFinanceProvider::build_logo_url("BRK.B", false), None);
    }

    #[test]
    fn test_parse_chart() {
        let payload = json!({
            "chart": {
                "result": [{
                    "indicators": {
                        "quote": [{
                            "close": [148.0, 149.5, null, 150.25]
                        }]
                    }
                }]
            }
        });
        let hist = YahooFinanceProvider::parse_chart(&payload).unwrap();
        assert_eq!(hist.points.len(), 3);
        assert_eq!(hist.min, 148.0);
        assert_eq!(hist.max, 150.25);
    }
}
