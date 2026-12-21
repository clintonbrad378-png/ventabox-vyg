pub fn r2(x: f64) -> f64 {
    ((x * 100.0) + 1e-9).round() / 100.0
}

/// Deja solo caracteres seguros para un nombre de archivo: letras, números,
/// espacio, guion y guion bajo. Se usa para proponer el nombre en los
/// diálogos de guardado de exportaciones (PDF, Excel, ...).
pub fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitiza_nombres_de_archivo() {
        assert_eq!(sanitize_filename("Reporte: ventas/2026"), "Reporte_ ventas_2026");
        assert_eq!(sanitize_filename("Existencias del día"), "Existencias del día");
        assert_eq!(sanitize_filename("a[b]c*d?e"), "a_b_c_d_e");
    }
}
