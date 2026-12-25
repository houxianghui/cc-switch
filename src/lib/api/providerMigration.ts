import { invoke } from "@tauri-apps/api/core";
import type { AppId } from "./types";

export type MigrationProtocol =
  | "anthropic"
  | "openai_chat"
  | "openai_responses"
  | "gemini_native";

export type MigrationPlanStatus =
  | "ready"
  | "readyWithWarnings"
  | "blocked"
  | "unsupported";

export type ModelSelectionMode = "multiple" | "single_primary" | "claude_roles";

export interface MigrationTargetInput {
  app: AppId;
  protocol?: string;
  baseUrl?: string;
  apiKey?: string;
  models?: string[];
  providerKey?: string;
  addToLive?: boolean;
  switchAfterAdd?: boolean;
  acknowledgedWarnings: string[];
}

export interface MigrationRequest {
  sourceId: string;
  targets: MigrationTargetInput[];
}

export interface MigrationIssue {
  code: string;
  detail?: string;
}

export interface MigrationPlan {
  app: AppId;
  status: MigrationPlanStatus;
  protocols: MigrationProtocol[];
  protocol?: MigrationProtocol;
  baseUrl: string;
  models: string[];
  modelMode: ModelSelectionMode;
  providerId?: string;
  warnings: string[];
  blockingIssues: MigrationIssue[];
}

export interface MigrationResult {
  app: AppId;
  providerId?: string;
  created: boolean;
  switched: boolean;
  warnings: string[];
  error?: string;
}

export const providerMigrationApi = {
  preview(request: MigrationRequest): Promise<MigrationPlan[]> {
    return invoke("previewProviderMigration", { request });
  },

  commit(request: MigrationRequest): Promise<MigrationResult[]> {
    return invoke("commitProviderMigration", { request });
  },
};
