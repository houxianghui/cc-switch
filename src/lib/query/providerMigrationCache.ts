import type { QueryClient } from "@tanstack/react-query";
import type { AppId } from "@/lib/api/types";
import { providersApi } from "@/lib/api";
import { refreshAdditiveLiveState } from "./additiveLiveState";

/** Migration writes through app-specific services; reuse their native-state invalidators. */
export async function invalidateMigratedAppCaches(
  queryClient: QueryClient,
  apps: AppId[],
): Promise<void> {
  const uniqueApps = [...new Set(apps)];
  await Promise.all(
    uniqueApps.map(async (app) => {
      await queryClient.invalidateQueries({ queryKey: ["providers", app] });
      await refreshAdditiveLiveState(queryClient, app);
    }),
  );

  try {
    await providersApi.updateTrayMenu();
  } catch {
    // Tray refresh is incidental; migration results remain the source of truth.
    console.warn("Failed to refresh tray after provider migration");
  }
}
