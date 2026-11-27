// SPDX-License-Identifier: LicenseRef-Proprietary
// Shared by the tests that start a hub: a port nothing is listening on.
import { createServer } from "node:net";

/** A port nothing is listening on. */
export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      server.close(() => resolve(port));
    });
  });
}
