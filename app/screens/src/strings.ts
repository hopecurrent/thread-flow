// SPDX-License-Identifier: LicenseRef-Proprietary
// The catalog: every word a person reads lives in strings.json, and the
// screens reach it through here.
import catalog from "./strings.json" with { type: "json" };
import type { CostView } from "../../generated/CostView.ts";
import type { Who } from "../../generated/Who.ts";

export type Catalog = typeof catalog;

/** The catalog in use. */
export const S: Catalog = catalog;

export type Vars = Readonly<Record<string, string | number>>;

/** A template with each `{name}` replaced by its value; an unknown name stays. */
export function fill(template: string, vars: Vars): string {
  return template.replace(/\{(\w+)\}/g, (whole, name: string) =>
    Object.hasOwn(vars, name) ? String(vars[name]) : whole,
  );
}

/** The forms of a counted phrase; a language with more forms adds them. */
export type Counted = Readonly<{ one: string; other: string }>;

/** The phrase for `n` things, in the form the catalog's language asks for. */
export function count(forms: Counted, n: number): string {
  const one = new Intl.PluralRules(S.lang).select(n) === "one";
  return fill(one ? forms.one : forms.other, { n });
}

/** An RFC 3339 time as the person's system writes dates. */
export function when(iso: string): string {
  return new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** The person in the catalog's word, or the character by its name. */
export function who(w: Who): string {
  if (w.kind === "person") return S.person;
  if (w.kind === "nobody") return S.nobody;
  return w.name;
}

/** Millionths of a dollar as money in the catalog's language: cents for a
 *  dollar or more, and four places below a dollar, where most model work
 *  costs. */
export function money(micros: number): string {
  const usd = micros / 1_000_000;
  return new Intl.NumberFormat(S.lang, {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: 2,
    maximumFractionDigits: usd >= 1 ? 2 : 4,
  }).format(usd);
}

/** What some requests cost, saying when part of it is a list price and how
 *  many requests have no price at all. */
export function cost(spent: CostView): string {
  const priced = spent.estimated_micro_usd > 0 ? S.cost.about : S.cost.billed;
  const amount = fill(priced, { money: money(spent.micro_usd) });
  const tokens = spent.input_tokens ?? 0;
  const withTokens =
    tokens > 0 ? fill(S.cost.withTokens, { amount, tokens: count(S.cost.tokens, tokens) }) : amount;
  if (spent.unpriced === 0) return withTokens;
  return fill(S.cost.withUnpriced, {
    amount: withTokens,
    unpriced: count(S.cost.unpriced, spent.unpriced),
  });
}
