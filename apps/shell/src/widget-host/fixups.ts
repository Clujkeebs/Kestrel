/** money() already writes the "$": a widget that puts one in front of it ("Earned: ${money(x)}"
 *  in JSX, or `$${money(x)}` in a template) showed "$$72.00" on the home screen (review 116).
 *  Runs on the compiled code, where JSX text has become a string next to the call. */
export function noDoubleDollar(code: string): string {
  return code
    .replace(/\$\$\{(\s*(?:money|moneyShort)\()/g, (_m, call: string) => "${" + call)
    .replace(/\$(["']),(\s*)((?:money|moneyShort)\()/g, (_m, q: string, sp: string, call: string) => q + "," + sp + call);
}

/** `new Date("2026-12-26")` is UTC midnight, which is Dec 25 west of Greenwich: a widget that
 *  formatted its own dates showed every balance due a day early (review 177). Inside the widget
 *  frame a day written as YYYY-MM-DD is that day in the device's own time zone. */
export function localDateOnly(Base: DateConstructor): DateConstructor {
  const fix = (a: unknown): unknown => (typeof a === "string" && /^\s*\d{4}-\d{2}-\d{2}\s*$/.test(a) ? `${a.trim()}T00:00:00` : a);
  return new Proxy(Base, {
    construct(target, args: unknown[], newTarget) {
      return Reflect.construct(target, args.length === 1 ? [fix(args[0])] : args, newTarget) as object;
    },
    get(target, prop) {
      if (prop === "parse") return (text: string) => target.parse(fix(text) as string);
      return Reflect.get(target, prop, target) as unknown;
    },
  });
}
