const KB = 1024;

/**
 * Google calls 1024 MB a GB: a plan of "15 GB" is 15 × 1024³ bytes. Counted in thousands, it would
 * be 16.1 GB here and 15 GB in Google's own app.
 */
export function bytesLabel(bytes: number): string {
  let [value, unit] = [bytes / KB ** 2, 'MB'];
  for (const next of ['GB', 'TB']) {
    // What would be written as 1024 or more goes to the next unit.
    if (Math.round(value) < KB) break;
    [value, unit] = [value / KB, next];
  }
  const digits = unit === 'MB' || value >= 100 ? 0 : 1;
  return `${Number(value.toFixed(digits))} ${unit}`;
}
