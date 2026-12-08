import { describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { providerMigrationApi } from "@/lib/api/providerMigration";
import type { MigrationRequest } from "@/lib/api/providerMigration";

describe("providerMigrationApi", () => {
  it("uses camelCase command names and preserves the request", async () => {
    const request: MigrationRequest = {
      sourceId: "claude-src",
      targets: [
        {
          app: "pi",
          models: ["claude-sonnet-5"],
          acknowledgedWarnings: [],
        },
      ],
    };
    vi.mocked(invoke).mockResolvedValue([]);

    await providerMigrationApi.preview(request);
    expect(invoke).toHaveBeenNthCalledWith(1, "previewProviderMigration", {
      request,
    });

    await providerMigrationApi.commit(request);
    expect(invoke).toHaveBeenNthCalledWith(2, "commitProviderMigration", {
      request,
    });
    expect(request).toEqual({
      sourceId: "claude-src",
      targets: [
        {
          app: "pi",
          models: ["claude-sonnet-5"],
          acknowledgedWarnings: [],
        },
      ],
    });
  });
});
