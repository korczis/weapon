/** The form of a value: its fields and their kinds, whatever stands in them. The records of the real
 * scanner are compared by it. */
export function form(value) {
  if (Array.isArray(value)) return [...new Set(value.map((one) => JSON.stringify(form(one))))].sort();
  if (value === null || typeof value !== 'object') return typeof value;
  return Object.fromEntries(Object.keys(value).sort().map((key) => [key, form(value[key])]));
}
