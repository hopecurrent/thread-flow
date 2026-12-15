// SPDX-License-Identifier: LicenseRef-Proprietary
// How a screen hands the person's click to the protocol.
import type { Intent } from "../../../generated/Intent.ts";
import type { KeyOp } from "../../../generated/KeyOp.ts";

export type Send = (intent: Intent) => void;

/** How the Settings screen hands a provider's key to the protocol. */
export type SendKey = (op: KeyOp) => void;
