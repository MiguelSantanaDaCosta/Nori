// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn icon(code: i64, is_day: bool) -> (char, &'static str) {
    let g = |cp: u32| char::from_u32(cp).unwrap_or('?');
    match code {
        0 => (if is_day { g(0xF0599) } else { g(0xF0594) }, "Céu limpo"),
        1 | 2 => (if is_day { g(0xF0595) } else { g(0xF0594) }, "Parcialmente nublado"),
        3 => (g(0xF0590), "Nublado"),
        45 | 48 => (g(0xF0591), "Névoa"),
        51..=57 => (g(0xF0597), "Garoa"),
        61 | 63 | 66 | 67 | 80 | 81 => (g(0xF0597), "Chuva"),
        65 | 82 => (g(0xF0596), "Chuva forte"),
        71..=77 | 85 | 86 => (g(0xF0598), "Neve"),
        95..=99 => (g(0xF067E), "Tempestade"),
        _ => (g(0xF0590), "—"),
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(8))).build().into()
}

fn get_json(url: &str, query: &[(&str, &str)]) -> Result<Value> {
    let mut req = agent().get(url);
    for (k, v) in query {
        req = req.query(k, v);
    }
    Ok(req.call()?.body_mut().read_json::<Value>()?)
}

/// (lat, lon) com cache em disco, para não repetir a busca de localização.
fn locate(s: &Settings) -> Result<(f64, f64)> {
    let key = s.weather.location.trim().to_lowercase();
    let cache = paths::cache_dir().join("location.json");
    if let Ok(txt) = std::fs::read_to_string(&cache) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            if v["key"] == key {
                if let (Some(a), Some(b)) = (v["lat"].as_f64(), v["lon"].as_f64()) {
                    return Ok((a, b));
                }
            }
        }
    }
    let (lat, lon) = if key == "auto" {
        let v = get_json("https://ipwho.is/", &[])?;
        (v["latitude"].as_f64().context("sem latitude")?, v["longitude"].as_f64().context("sem longitude")?)
    } else {
        let v = get_json("https://geocoding-api.open-meteo.com/v1/search", &[("name", &key), ("count", "1")])?;
        let r = v["results"].get(0).with_context(|| format!("cidade não encontrada: {key}"))?;
        (r["latitude"].as_f64().context("sem latitude")?, r["longitude"].as_f64().context("sem longitude")?)
    };
    std::fs::create_dir_all(paths::cache_dir())?;
    std::fs::write(&cache, json!({ "key": key, "lat": lat, "lon": lon }).to_string())?;
    Ok((lat, lon))
}

fn fetch(s: &Settings) -> Result<Value> {
    let (lat, lon) = locate(s)?;
    let unit = if s.weather.unit == "imperial" { "fahrenheit" } else { "celsius" };
    let v = get_json(
        "https://api.open-meteo.com/v1/forecast",
        &[("latitude", &lat.to_string()), ("longitude", &lon.to_string()), ("current", "temperature_2m,weather_code,is_day"), ("temperature_unit", unit)],
    )?;
    let cur = &v["current"];
    let temp = cur["temperature_2m"].as_f64().context("resposta sem temperatura")?;
    let (ic, desc) = icon(cur["weather_code"].as_i64().unwrap_or(-1), cur["is_day"].as_i64().unwrap_or(1) == 1);
    Ok(json!({ "icon": ic.to_string(), "temp": format!("{:.0}°", temp), "desc": desc }))
}

/// Imprime o JSON do widget. Nunca falha: em erro mostra o último valor ou "--".
pub fn print(s: &Settings) -> Result<()> {
    let fallback = json!({ "icon": char::from_u32(0xF05AA).unwrap().to_string(), "temp": "--", "desc": "sem dados" });
    if !s.weather.enabled {
        println!("{}", json!({ "icon": char::from_u32(0xF0590).unwrap().to_string(), "temp": "--", "desc": "desligado" }));
        return Ok(());
    }
    let cache = paths::cache_dir().join("weather.json");
    let key = format!("{}|{}", s.weather.location.to_lowercase(), s.weather.unit);
    let ttl = (s.weather.interval_min.max(1) as u64) * 60;
    let cached: Option<Value> = std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached {
        if c["key"] == key && now().saturating_sub(c["ts"].as_u64().unwrap_or(0)) < ttl.saturating_sub(30) {
            println!("{}", c["data"]);
            return Ok(());
        }
    }
    match fetch(s) {
        Ok(data) => {
            std::fs::create_dir_all(paths::cache_dir())?;
            std::fs::write(&cache, json!({ "key": key, "ts": now(), "data": data }).to_string())?;
            println!("{data}");
        }
        Err(e) => {
            eprintln!("weather: {e:#}");
            match cached {
                Some(c) if c["key"] == key => println!("{}", c["data"]),
                _ => println!("{fallback}"),
            }
        }
    }
    Ok(())
}

#[allow(dead_code)]
pub fn require_enabled(s: &Settings) -> Result<()> {
    if !s.weather.enabled {
        bail!("clima desligado (weather.enabled = false)");
    }
    Ok(())
}
