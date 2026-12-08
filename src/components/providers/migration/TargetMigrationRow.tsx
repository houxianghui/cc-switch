import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AppGlyph, APP_DISPLAY_NAME } from "@/components/shell/AppGlyph";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { fetchModelsForConfig } from "@/lib/api/model-fetch";
import type { MigrationPlan } from "@/lib/api/providerMigration";
import type { TargetDraft } from "./types";

interface TargetMigrationRowProps {
  plan: MigrationPlan;
  draft: TargetDraft;
  sourceApiKey?: string;
  onPatch: (patch: Partial<TargetDraft>) => void;
}

export function TargetMigrationRow({
  plan,
  draft,
  sourceApiKey,
  onPatch,
}: TargetMigrationRowProps) {
  const { t } = useTranslation();
  const [fetching, setFetching] = useState(false);
  const [fetchError, setFetchError] = useState<string | null>(null);
  const blocked = plan.status === "blocked" || plan.status === "unsupported";
  const warningsAcknowledged = plan.warnings.every((code) =>
    draft.acknowledgedWarnings.includes(code),
  );

  const codeText = (
    kind: "warnings" | "issues",
    code: string,
    detail?: string,
  ) =>
    t(`providerMigration.${kind}.${code}`, {
      detail,
      defaultValue: t(`providerMigration.${kind}.other`, { detail }),
    });

  const toggleModel = (model: string, checked: boolean) => {
    const models = checked
      ? [...new Set([...draft.models, model])]
      : draft.models.filter((id) => id !== model);
    onPatch({ models });
  };

  const fetchModels = async () => {
    const apiKey = draft.apiKey || sourceApiKey || "";
    if (!draft.baseUrl || !apiKey) {
      setFetchError(t("providerMigration.apiKeyRequiredForFetch"));
      return;
    }
    setFetching(true);
    setFetchError(null);
    try {
      const apiFormat =
        plan.protocol === "anthropic"
          ? "anthropic-messages"
          : plan.protocol === "gemini_native"
            ? "google-generative-ai"
            : plan.protocol === "openai_responses"
              ? "openai-responses"
              : "openai-completions";
      const models = await fetchModelsForConfig(
        draft.baseUrl,
        apiKey,
        undefined,
        undefined,
        undefined,
        { apiFormat },
      );
      onPatch({
        models: [...new Set(models.map((model) => model.id))],
      });
    } catch (error) {
      setFetchError(error instanceof Error ? error.message : String(error));
    } finally {
      setFetching(false);
    }
  };

  return (
    <div
      className="rounded-lg border p-3"
      data-testid={`migration-target-${plan.app}`}
      data-status={plan.status}
    >
      <div className="flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1 h-4 w-4"
          checked={draft.selected && !blocked}
          disabled={blocked}
          aria-label={t("providerMigration.selectApp", {
            app: APP_DISPLAY_NAME[plan.app],
          })}
          onChange={(event) => onPatch({ selected: event.target.checked })}
        />
        <AppGlyph app={plan.app} size={20} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-medium">{APP_DISPLAY_NAME[plan.app]}</span>
            <span className="text-xs text-fg-3">
              {t(`providerMigration.status.${plan.status}`)}
            </span>
          </div>

          {!blocked && draft.selected && (
            <div className="mt-3 grid gap-2 sm:grid-cols-2">
              <select
                className="h-9 rounded-md border bg-bg px-2 text-sm"
                aria-label={t("providerMigration.protocol")}
                value={draft.protocol ?? plan.protocol ?? ""}
                onChange={(event) => onPatch({ protocol: event.target.value })}
              >
                {plan.protocols.map((protocol) => (
                  <option key={protocol} value={protocol}>
                    {t(`providerMigration.protocols.${protocol}`)}
                  </option>
                ))}
              </select>
              <Input
                aria-label={t("providerMigration.baseUrl")}
                value={draft.baseUrl}
                onChange={(event) => onPatch({ baseUrl: event.target.value })}
              />
              <Input
                type="password"
                autoComplete="off"
                aria-label={t("providerMigration.apiKeyOverride")}
                placeholder={t("providerMigration.apiKeyOverridePlaceholder")}
                value={draft.apiKey}
                onChange={(event) => onPatch({ apiKey: event.target.value })}
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={fetching}
                onClick={() => void fetchModels()}
              >
                {fetching
                  ? t("providerMigration.fetchingModels")
                  : t("providerMigration.fetchModels")}
              </Button>
            </div>
          )}

          {!blocked && draft.selected && (
            <div className="mt-3 space-y-2">
              <div className="text-xs font-medium text-fg-2">
                {t("providerMigration.models")}
              </div>
              {plan.modelMode === "multiple" && (
                <div
                  className="flex flex-wrap gap-3"
                  data-testid={`migration-models-${plan.app}`}
                >
                  {[...new Set([...plan.models, ...draft.models])].map(
                    (model) => (
                      <label
                        key={model}
                        className="flex items-center gap-1 text-xs"
                      >
                        <input
                          type="checkbox"
                          checked={draft.models.includes(model)}
                          onChange={(event) =>
                            toggleModel(model, event.target.checked)
                          }
                        />
                        <span className="max-w-56 truncate" title={model}>
                          {model}
                        </span>
                      </label>
                    ),
                  )}
                </div>
              )}
              {plan.modelMode === "single_primary" && (
                <select
                  className="h-9 w-full rounded-md border bg-bg px-2 text-sm"
                  aria-label={t("providerMigration.models")}
                  value={draft.models[0] ?? ""}
                  onChange={(event) =>
                    onPatch({ models: [event.target.value] })
                  }
                >
                  {plan.models.map((model) => (
                    <option key={model} value={model}>
                      {model}
                    </option>
                  ))}
                </select>
              )}
              {plan.modelMode === "claude_roles" && (
                <p className="text-xs text-fg-2">
                  {t("providerMigration.claudeRolesHint")}
                </p>
              )}
            </div>
          )}

          {fetchError && (
            <p className="mt-2 text-xs text-danger">{fetchError}</p>
          )}

          {plan.warnings.length > 0 && draft.selected && (
            <div className="mt-3 space-y-1 rounded-md bg-amber-500/10 p-2 text-xs">
              {plan.warnings.map((code) => (
                <p key={code}>{codeText("warnings", code)}</p>
              ))}
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={warningsAcknowledged}
                  aria-label={t("providerMigration.confirmWarnings")}
                  onChange={(event) =>
                    onPatch({
                      acknowledgedWarnings: event.target.checked
                        ? [...plan.warnings]
                        : [],
                    })
                  }
                />
                <span>{t("providerMigration.confirmWarnings")}</span>
              </label>
            </div>
          )}

          {plan.blockingIssues.length > 0 && (
            <div className="mt-2 space-y-1 text-xs text-danger">
              {plan.blockingIssues.map((issueItem) => (
                <p key={`${issueItem.code}-${issueItem.detail ?? ""}`}>
                  {codeText("issues", issueItem.code, issueItem.detail)}
                </p>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
