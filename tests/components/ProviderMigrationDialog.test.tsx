import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import { ProviderMigrationDialog } from "@/components/providers/migration/ProviderMigrationDialog";
import { MIGRATION_TARGET_IDS } from "@/components/providers/migration/types";
import { providerMigrationApi } from "@/lib/api/providerMigration";
import type {
  MigrationPlan,
  MigrationResult,
} from "@/lib/api/providerMigration";

vi.mock("@/lib/api/providerMigration", () => ({
  providerMigrationApi: {
    preview: vi.fn(),
    commit: vi.fn(),
  },
}));

function plan(app: string, patch: Partial<MigrationPlan> = {}): MigrationPlan {
  return {
    app: app as MigrationPlan["app"],
    status: "ready",
    protocols: ["anthropic"],
    protocol: "anthropic",
    baseUrl: "https://api.example.com",
    models: ["claude-sonnet-5"],
    modelMode: "multiple",
    warnings: [],
    blockingIssues: [],
    ...patch,
  };
}

function plans(): MigrationPlan[] {
  return MIGRATION_TARGET_IDS.map((app) => {
    if (app === "pi") {
      return plan(app, { models: ["m1", "m2"] });
    }
    if (app === "workbuddy") {
      return plan(app, {
        status: "readyWithWarnings",
        protocols: ["openai_chat"],
        protocol: "openai_chat",
        modelMode: "multiple",
        warnings: ["urlNeedsReview"],
      });
    }
    if (app === "gemini") {
      return plan(app, {
        status: "blocked",
        protocols: ["gemini_native"],
        protocol: "gemini_native",
        modelMode: "single_primary",
        blockingIssues: [{ code: "invalidBaseUrl" }],
      });
    }
    return plan(app, {
      status: "blocked",
      blockingIssues: [{ code: "unsupportedTarget" }],
    });
  });
}

function renderDialog(onComplete = vi.fn()) {
  return render(
    <ProviderMigrationDialog
      open
      sourceId="claude-src"
      sourceName="Claude Source"
      onOpenChange={vi.fn()}
      onComplete={onComplete}
    />,
  );
}

describe("ProviderMigrationDialog", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(providerMigrationApi.preview).mockResolvedValue(plans());
  });

  it("lists all targets, disables blocked ones, and requires warning acknowledgement", async () => {
    vi.mocked(providerMigrationApi.commit).mockResolvedValue([
      {
        app: "pi",
        providerId: "pi-new",
        created: true,
        switched: false,
        warnings: [],
      },
      {
        app: "workbuddy",
        created: false,
        switched: false,
        warnings: ["urlNeedsReview"],
        error: "modelIdConflict: m1",
      },
    ] satisfies MigrationResult[]);

    renderDialog();

    const piRow = await screen.findByTestId("migration-target-pi");
    const workbuddyRow = screen.getByTestId("migration-target-workbuddy");
    const geminiRow = screen.getByTestId("migration-target-gemini");
    expect(screen.getAllByTestId(/^migration-target-/)).toHaveLength(18);
    expect(within(geminiRow).getByRole("checkbox")).toBeDisabled();

    fireEvent.click(within(piRow).getByRole("checkbox"));
    fireEvent.click(within(workbuddyRow).getByRole("checkbox"));
    fireEvent.click(
      screen.getByRole("button", { name: "providerMigration.migrate" }),
    );

    await waitFor(() =>
      expect(providerMigrationApi.preview).toHaveBeenCalled(),
    );
    expect(providerMigrationApi.commit).not.toHaveBeenCalled();

    fireEvent.click(
      within(workbuddyRow).getByRole("checkbox", {
        name: "providerMigration.confirmWarnings",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "providerMigration.migrate" }),
    );

    await waitFor(() =>
      expect(providerMigrationApi.commit).toHaveBeenCalledTimes(1),
    );
    const request = vi.mocked(providerMigrationApi.commit).mock.calls[0][0];
    expect(request.sourceId).toBe("claude-src");
    expect(request.targets).toHaveLength(2);
    const workbuddy = request.targets.find(
      (target) => target.app === "workbuddy",
    );
    expect(workbuddy?.acknowledgedWarnings).toEqual(["urlNeedsReview"]);

    expect(
      await screen.findByText("providerMigration.partialSuccess"),
    ).toBeInTheDocument();
    expect(screen.queryByText("modelIdConflict: m1")).not.toBeInTheDocument();
    expect(
      screen.getAllByText(
        /providerMigration\.issues\.(modelIdConflict|other)|Model ID is already owned/,
      ).length,
    ).toBeGreaterThan(0);
  });

  it("uses checkboxes for multiple models and a select for single-primary targets", async () => {
    vi.mocked(providerMigrationApi.preview).mockResolvedValue(
      MIGRATION_TARGET_IDS.map((app) =>
        plan(app, {
          status: "ready",
          modelMode: app === "pi" ? "multiple" : "single_primary",
          models: app === "pi" ? ["m1", "m2"] : ["m1"],
        }),
      ),
    );
    renderDialog();

    const piRow = await screen.findByTestId("migration-target-pi");
    const codexRow = screen.getByTestId("migration-target-codex");
    fireEvent.click(within(piRow).getByRole("checkbox"));
    fireEvent.click(within(codexRow).getByRole("checkbox"));
    expect(
      within(piRow).getAllByRole("checkbox").length,
    ).toBeGreaterThanOrEqual(3);
    expect(
      within(codexRow).getByRole("combobox", {
        name: "providerMigration.models",
      }),
    ).toBeInTheDocument();
  });
});
