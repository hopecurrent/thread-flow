// SPDX-License-Identifier: LicenseRef-Proprietary
// How a screen hands the person's click to the protocol.
import type { Intent } from "../../../generated/Intent.ts";

export type Send = (intent: Intent) => void;
