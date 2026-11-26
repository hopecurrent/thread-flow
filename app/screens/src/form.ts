// SPDX-License-Identifier: LicenseRef-Proprietary
// The part of a form a handler reads and clears. A real form has this shape,
// and so does a test's stand-in. The dataset is writable, since a line that
// answers a draft takes a fresh request key once it has sent.

export type Field = {
  readonly name: string;
  value: string;
  readonly checked: boolean;
  disabled: boolean;
  focus(): void;
};

/** A form: its controls, and its data attributes. */
export type Fields = {
  readonly elements: Iterable<Field>;
  readonly dataset?: Record<string, string | undefined>;
};

/** The controls named `name`. */
export function named(fields: Fields, name: string): Field[] {
  return [...fields.elements].filter((field) => field.name === name);
}

/** Whether a person wrote nothing in a field. */
export function isBlank(field: Field): boolean {
  return field.value.trim() === "";
}
