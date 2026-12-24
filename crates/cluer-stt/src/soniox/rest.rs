//! API REST de Soniox: modelos disponibles y gasto del mes (con la clave de proyecto).
//! El saldo de la cuenta exige una clave de organización, así que no se consulta.

use std::time::{SystemTime, UNIX_EPOCH};

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{AccountInfo, ModelInfo},
};
use serde_json::Value;

use super::protocol::error_for;

pub(crate) const DEFAULT_API: &str = "https://api.soniox.com/v1";

pub(crate) async fn get_json(url: &str, key: &Secret) -> Result<Value, AdapterError> {
    let resp = reqwest::Client::new()
        .get(url)
        .bearer_auth(key.expose())
        .send()
        .await
        .map_err(|e| AdapterError::Backend(format!("Soniox: {e}")))?;
    let status = resp.status().as_u16();
    let body = resp.text().await.map_err(|e| AdapterError::Backend(format!("Soniox: {e}")))?;
    let v: Value = serde_json::from_str(&body)
        .map_err(|e| AdapterError::Backend(format!("Soniox: respuesta no válida: {e}")))?;
    if !(200..300).contains(&status) {
        let field = |k: &str| v.get(k).and_then(Value::as_str);
        return Err(error_for(status, field("error_type"), field("message").or(field("error_message"))));
    }
    Ok(v)
}

/// Solo los modelos de tiempo real (los `async` no sirven para una conversación en vivo).
pub(crate) fn realtime_models(v: &Value) -> Vec<ModelInfo> {
    let list = v.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter()
        .filter(|m| m.get("transcription_mode").and_then(Value::as_str) == Some("real_time"))
        .filter_map(|m| {
            Some(ModelInfo {
                id: m.get("id")?.as_str()?.to_owned(),
                name: m.get("name").and_then(Value::as_str).map(str::to_owned),
            })
        })
        .collect()
}

/// Fecha civil (año, mes, día) de un día contado desde 1970-01-01 (algoritmo de H. Hinnant).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Ventana "este mes": desde el día 1 a las 00:00 UTC hasta mañana a las 00:00 UTC.
pub(crate) fn month_window(unix_secs: i64) -> (String, String) {
    let today = unix_secs.div_euclid(86_400);
    let (y, m, _) = civil(today);
    let (ty, tm, td) = civil(today + 1);
    (format!("{y:04}-{m:02}-01T00:00:00Z"), format!("{ty:04}-{tm:02}-{td:02}T00:00:00Z"))
}

pub(crate) fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// `{"total": {"total_cost_usd": "0.25", "total_duration_ms": 1800000, ...}}`.
pub(crate) fn usage_account(v: &Value) -> AccountInfo {
    let total = v.get("total").unwrap_or(v);
    let cost = total.get("total_cost_usd").and_then(Value::as_str).unwrap_or("0");
    let cost = cost.parse::<f64>().map_or_else(|_| cost.to_owned(), |c| format!("{c:.2}"));
    let minutes = total.get("total_duration_ms").and_then(Value::as_u64).unwrap_or(0) / 60_000;
    AccountInfo {
        lines: vec![
            format!("Gastado este mes: USD {cost} ({minutes} min de audio)"),
            "El saldo solo se ve en console.soniox.com (pide una clave de organización).".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_only_realtime_models() {
        let v = json!({"models": [
            {"id": "stt-rt-v4", "name": "Real-time v4", "transcription_mode": "real_time"},
            {"id": "stt-async-v4", "transcription_mode": "async"},
            {"transcription_mode": "real_time"}
        ]});
        assert_eq!(
            realtime_models(&v),
            [ModelInfo { id: "stt-rt-v4".into(), name: Some("Real-time v4".into()) }]
        );
        assert!(realtime_models(&json!({})).is_empty());
    }

    #[test]
    fn computes_this_month_in_utc() {
        // 2026-12-23 21:00 UTC
        assert_eq!(
            month_window(1_798_059_600),
            ("2026-12-01T00:00:00Z".into(), "2026-12-24T00:00:00Z".into())
        );
        // Último día del año: la ventana termina el 1 de enero.
        assert_eq!(month_window(1_798_675_200 + 3600).1, "2027-01-01T00:00:00Z");
        // 2024-02-29 (bisiesto)
        assert_eq!(
            month_window(1_709_164_800),
            ("2024-02-01T00:00:00Z".into(), "2024-03-01T00:00:00Z".into())
        );
        assert!(now_secs() > 1_700_000_000);
    }

    #[test]
    fn formats_usage() {
        let a =
            usage_account(&json!({"total": {"total_cost_usd": "0.2567", "total_duration_ms": 1_800_000}}));
        assert_eq!(a.lines[0], "Gastado este mes: USD 0.26 (30 min de audio)");
        assert_eq!(usage_account(&json!({})).lines[0], "Gastado este mes: USD 0.00 (0 min de audio)");
    }
}
