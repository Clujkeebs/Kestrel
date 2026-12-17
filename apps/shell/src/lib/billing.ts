/** Kestrel Cloud plans (server only). Stripe hosts checkout and the billing portal. */
export interface PlanCard {
  id: "free" | "pro" | "max";
  name: string;
  price: number;
  lines: string[];
}
export interface BillingInfo {
  available: boolean;
  owner: boolean;
  plans: PlanCard[];
  state?: { plan: PlanCard["id"]; status: string; renewsAt: number | null; cancelAtPeriodEnd: boolean };
  routineRunsLeft?: number | null;
  storageLimit?: number | null;
  storageUsed?: number;
}

async function api<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    credentials: "same-origin",
    headers: { "X-Kestrel": "1", ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new Error(json.error ?? `Error ${res.status}`);
  return json;
}

export const billing = {
  info: () => api<BillingInfo>("/v1/billing"),
  checkout: (plan: "pro" | "max") => api<{ url: string }>("/v1/billing/checkout", { plan }),
  portal: () => api<{ url: string }>("/v1/billing/portal", {}),
};
