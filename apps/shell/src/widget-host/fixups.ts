/** money() already writes the "$": a widget that puts one in front of it ("Earned: ${money(x)}"
 *  in JSX, or `$${money(x)}` in a template) showed "$$72.00" on the home screen (review 116).
 *  Runs on the compiled code, where JSX text has become a string next to the call. */
export function noDoubleDollar(code: string): string {
  return code
    .replace(/\$\$\{(\s*(?:money|moneyShort)\()/g, (_m, call: string) => "${" + call)
    .replace(/\$(["']),(\s*)((?:money|moneyShort)\()/g, (_m, q: string, sp: string, call: string) => q + "," + sp + call);
}
