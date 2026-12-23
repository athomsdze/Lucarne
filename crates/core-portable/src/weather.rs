//! Réponses d'Open-Meteo : seules les valeurs utiles sont lues, tout le reste est ignoré.

use crate::date::Moment;
use serde::{Deserialize, Serialize};

/// Coordonnées en centièmes de degré : assez pour la météo, trop peu pour situer un logement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    pub lat: i32,
    pub lon: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Rain,
    Snow,
    Storm,
    Fog,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub now: i32,
    pub code: u32,
    /// Heure locale de la ville, code du ciel et température, toutes les deux heures.
    pub hours: Vec<(u32, i32)>,
    /// Jour de semaine, ciel, minimum et maximum.
    pub days: Vec<(usize, Sky, i32, i32)>,
}

pub fn sky(code: u32) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "Ciel dégagé"),
        1 | 2 => (Sky::Partly, "Éclaircies"),
        3 => (Sky::Cloudy, "Couvert"),
        45 | 48 => (Sky::Fog, "Brouillard"),
        51..=57 => (Sky::Rain, "Bruine"),
        61..=67 => (Sky::Rain, "Pluie"),
        71..=77 | 85 | 86 => (Sky::Snow, "Neige"),
        80..=82 => (Sky::Rain, "Averses"),
        95..=99 => (Sky::Storm, "Orage"),
        _ => (Sky::Cloudy, "Nuageux"),
    }
}

pub fn city_path(name: &str) -> String {
    let mut q = String::new();
    for b in name.trim().bytes().take(120) {
        if b.is_ascii_alphanumeric() || b == b'-' {
            q.push(b as char);
        } else {
            q.push_str(&format!("%{b:02X}"));
        }
    }
    format!("/v1/search?name={q}&count=6&language=fr&format=json")
}

pub fn forecast_path(c: &City) -> String {
    let deg = |v: i32| f64::from(v) / 100.0;
    format!(
        "/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code&hourly=temperature_2m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4",
        deg(c.lat),
        deg(c.lon)
    )
}

/// Première ville trouvée.
pub fn read_city(bytes: &[u8]) -> Option<City> {
    read_cities(bytes).into_iter().next().map(|c| c.0)
}

/// Villes trouvées, avec leur région et leur pays pour distinguer les homonymes.
pub fn read_cities(bytes: &[u8]) -> Vec<(City, String)> {
    #[derive(Deserialize)]
    struct Reply {
        results: Vec<Place>,
    }
    #[derive(Deserialize)]
    struct Place {
        name: String,
        latitude: f64,
        longitude: f64,
        admin1: Option<String>,
        country: Option<String>,
    }
    let clean = |s: &str| -> String { s.chars().filter(|c| !c.is_control()).take(40).collect() };
    serde_json::from_slice::<Reply>(bytes)
        .map_or(vec![], |r| r.results)
        .into_iter()
        .filter(|p| p.latitude.abs() <= 90.0 && p.longitude.abs() <= 180.0)
        .take(6)
        .map(|p| {
            let place = [p.admin1.as_deref(), p.country.as_deref()];
            let place: Vec<String> = place.into_iter().flatten().map(clean).collect();
            let city = City {
                name: clean(&p.name),
                lat: (p.latitude * 100.0).round() as i32,
                lon: (p.longitude * 100.0).round() as i32,
            };
            (city, place.join(", "))
        })
        .collect()
}

pub fn read_forecast(bytes: &[u8]) -> Option<Forecast> {
    #[derive(Deserialize)]
    struct Reply {
        current: Current,
        hourly: Hourly,
        daily: Daily,
    }
    #[derive(Deserialize)]
    struct Current {
        time: String,
        temperature_2m: f64,
        weather_code: u32,
    }
    #[derive(Deserialize)]
    struct Hourly {
        time: Vec<String>,
        temperature_2m: Vec<Option<f64>>,
    }
    #[derive(Deserialize)]
    struct Daily {
        time: Vec<String>,
        weather_code: Vec<Option<u32>>,
        temperature_2m_max: Vec<Option<f64>>,
        temperature_2m_min: Vec<Option<f64>>,
    }
    let r: Reply = serde_json::from_slice(bytes).ok()?;
    let round = |v: f64| v.clamp(-99.0, 99.0).round() as i32;
    let now = r.current.time.get(..13)?.to_owned();
    let start = r.hourly.time.iter().position(|t| t.starts_with(&now))?;
    let hours = (1..=5).filter_map(|i| {
        let at = start + i * 2;
        let hour = r.hourly.time.get(at)?.get(11..13)?.parse().ok()?;
        Some((hour, round((*r.hourly.temperature_2m.get(at)?)?)))
    });
    let days = (1..4).filter_map(|i| {
        let mut d = r.daily.time.get(i)?.split('-');
        let mut part = || d.next()?.parse::<i32>().ok();
        let date = Moment::date(part()?, part()? as u32, part()? as u32);
        if !date.valid() {
            return None;
        }
        let get = |v: &[Option<f64>]| v.get(i).copied().flatten().map(round);
        let code = r.daily.weather_code.get(i).copied().flatten()?;
        Some((
            date.weekday(),
            sky(code).0,
            get(&r.daily.temperature_2m_min)?,
            get(&r.daily.temperature_2m_max)?,
        ))
    });
    Some(Forecast {
        now: round(r.current.temperature_2m),
        code: r.current.weather_code,
        hours: hours.collect(),
        days: days.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_et_refus() {
        let city = read_city(
            br#"{"results":[{"name":"Brest","latitude":48.39029,"longitude":-4.48628,"x":1}]}"#,
        )
        .unwrap();
        assert_eq!((city.lat, city.lon), (4839, -449));
        let two = read_cities(
            br#"{"results":[{"name":"Brest","latitude":48.4,"longitude":-4.5,"admin1":"Bretagne","country":"France"},{"name":"Brest","latitude":52.1,"longitude":23.7}]}"#,
        );
        assert_eq!(
            (two.len(), two[0].1.as_str(), two[1].1.as_str()),
            (2, "Bretagne, France", "")
        );
        assert!(forecast_path(&city).contains("latitude=48.39&longitude=-4.49&"));
        assert!(city_path("Saint Malo&x=1").contains("name=Saint%20Malo%26x%3D1&"));
        let hours: Vec<String> = (0..24)
            .map(|h| format!("\"2026-12-22T{h:02}:00\""))
            .collect();
        let json = format!(
            r#"{{"current":{{"time":"2026-12-22T10:15","temperature_2m":10.6,"weather_code":2}},
            "hourly":{{"time":[{}],"temperature_2m":[{}]}},
            "daily":{{"time":["2026-12-22","2026-12-23"],"weather_code":[3,61],"temperature_2m_max":[12.2,11.0],"temperature_2m_min":[6.5,null]}}}}"#,
            hours.join(","),
            (0..24).map(|h| h.to_string()).collect::<Vec<_>>().join(",")
        );
        let f = read_forecast(json.as_bytes()).unwrap();
        assert_eq!((f.now, f.hours[0], f.hours.len()), (11, (12, 12), 5));
        assert!(f.days.is_empty());
        for bad in [
            "",
            "{}",
            "[]",
            r#"{"results":[]}"#,
            r#"{"current":{"time":"é"}}"#,
        ] {
            assert!(read_city(bad.as_bytes()).is_none() && read_forecast(bad.as_bytes()).is_none());
        }
    }
}
