import type { AppId } from "@/lib/api";
import type { MigrationPlan } from "@/lib/api/providerMigration";

export const MIGRATION_TARGET_IDS: AppId[] = [
  "claude-desktop",
  "codex",
  "gemini",
  "grokbuild",
  "opencode",
  "openclaw",
  "hermes",
  "pi",
  "mcode",
  "kimi",
  "dsh",
  "agy",
  "omp",
  "copilot",
  "workbuddy",
  "codebuddy",
  "zcode",
  "qoder",
];

export interface TargetDraft {
  selected: boolean;
  protocol?: string;
  baseUrl: string;
  apiKey: string;
  models: string[];
  addToLive: boolean;
  switchAfterAdd: boolean;
  acknowledgedWarnings: string[];
}

export function createTargetDraft(plan: MigrationPlan): TargetDraft {
  return {
    selected: false,
    protocol: plan.protocol,
    baseUrl: plan.baseUrl,
    apiKey: "",
    models: [...plan.models],
    addToLive: true,
    switchAfterAdd: false,
    acknowledgedWarnings: [],
  };
}
