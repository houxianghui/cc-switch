import { QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { providersApi } from "@/lib/api";
import { invalidateMigratedAppCaches } from "@/lib/query/providerMigrationCache";

describe("invalidateMigratedAppCaches", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("invalidates provider and native-state queries for each attempted app only", async () => {
    const tray = vi
      .spyOn(providersApi, "updateTrayMenu")
      .mockResolvedValue(true);
    const client = new QueryClient();
    client.setQueryData(["providers", "pi"], { p: {} });
    client.setQueryData(["pi", "currentState"], { enabledProviderIds: [] });
    client.setQueryData(["providers", "workbuddy"], { w: {} });
    client.setQueryData(["opencodeLiveProviderIds"], ["custom"]);
    client.setQueryData(["providers", "codex"], { c: {} });

    await invalidateMigratedAppCaches(client, ["pi", "workbuddy", "opencode"]);

    expect(client.getQueryState(["providers", "pi"])?.isInvalidated).toBe(true);
    expect(client.getQueryState(["pi", "currentState"])?.isInvalidated).toBe(
      true,
    );
    expect(
      client.getQueryState(["providers", "workbuddy"])?.isInvalidated,
    ).toBe(true);
    expect(
      client.getQueryState(["opencodeLiveProviderIds"])?.isInvalidated,
    ).toBe(true);
    expect(client.getQueryState(["providers", "codex"])?.isInvalidated).toBe(
      false,
    );
    expect(tray).toHaveBeenCalledTimes(1);
  });
});
