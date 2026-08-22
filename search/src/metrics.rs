use hdrhistogram::Histogram;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Contadores e histograma de latência do serviço, atualizados a cada
/// query e lidos pela RPC `StreamMetrics`.
///
/// **Por que `hdrhistogram` em vez de guardar as últimas N latências num
/// `Vec`**: HDR Histogram tem custo de memória e de `record()` constantes
/// (não cresce com o número de queries) e dá percentis com erro relativo
/// limitado por design — a ferramenta certa para p50/p99 de latência, não
/// uma reimplementação manual de "pega as últimas N e ordena".
///
/// **Por que QPS aqui é uma média cumulativa** (`queries_total / uptime`),
/// não uma janela deslizante: é o suficiente para o caso de uso (um
/// dashboard/CLI olhando a saúde do serviço) e evita mais um buffer
/// temporal com sua própria política de expiração. Uma janela deslizante
/// de verdade seria a extensão natural se picos recentes de tráfego
/// importassem mais que a média histórica.
pub struct Metrics {
    started_at: Instant,
    queries_total: AtomicU64,
    latencies_us: Mutex<Histogram<u64>>,
}

pub struct Snapshot {
    pub queries_total: u64,
    pub queries_per_second: f64,
    pub p50_latency_ms: f64,
    pub p99_latency_ms: f64,
    pub uptime_seconds: u64,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            queries_total: AtomicU64::new(0),
            // sigfigs=3: erro relativo de até 0.1% em qualquer percentil,
            // suficiente para observabilidade e barato o bastante para
            // gravar em todo request sem se tornar o gargalo.
            latencies_us: Mutex::new(Histogram::new(3).expect("configuração de histograma válida")),
        }
    }

    pub fn record_query(&self, elapsed: Duration) {
        self.queries_total.fetch_add(1, Ordering::Relaxed);
        let micros = elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        // Um valor fora do range configurado do histograma é descartado
        // silenciosamente pelo hdrhistogram (`record` retorna Err) — não
        // há como uma latência inválida derrubar a coleta de métricas.
        let _ = self.latencies_us.lock().unwrap().record(micros);
    }

    pub fn snapshot(&self) -> Snapshot {
        let uptime = self.started_at.elapsed();
        let queries_total = self.queries_total.load(Ordering::Relaxed);
        let histogram = self.latencies_us.lock().unwrap();

        let uptime_secs = uptime.as_secs_f64();
        let queries_per_second = if uptime_secs > 0.0 {
            queries_total as f64 / uptime_secs
        } else {
            0.0
        };

        Snapshot {
            queries_total,
            queries_per_second,
            p50_latency_ms: micros_to_ms(histogram.value_at_quantile(0.50)),
            p99_latency_ms: micros_to_ms(histogram.value_at_quantile(0.99)),
            uptime_seconds: uptime.as_secs(),
        }
    }
}

fn micros_to_ms(micros: u64) -> f64 {
    micros as f64 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_zero() {
        let metrics = Metrics::new();
        let snap = metrics.snapshot();
        assert_eq!(snap.queries_total, 0);
        assert_eq!(snap.p50_latency_ms, 0.0);
    }

    #[test]
    fn counts_every_recorded_query() {
        let metrics = Metrics::new();
        for _ in 0..5 {
            metrics.record_query(Duration::from_millis(10));
        }
        assert_eq!(metrics.snapshot().queries_total, 5);
    }

    #[test]
    fn percentiles_reflect_recorded_latencies() {
        let metrics = Metrics::new();
        for ms in 1..=100u64 {
            metrics.record_query(Duration::from_millis(ms));
        }
        let snap = metrics.snapshot();
        // hdrhistogram com sigfigs=3 tem erro relativo pequeno, não zero.
        assert!((snap.p50_latency_ms - 50.0).abs() < 1.0);
        assert!((snap.p99_latency_ms - 99.0).abs() < 1.0);
    }
}
