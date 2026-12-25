import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { APP_DISPLAY_NAME } from "@/components/shell/AppGlyph";
import { appHas } from "@/config/appSpecs";
import { toast } from "@/lib/toast";
import type { AppId } from "@/lib/api";
import {
  providerMigrationApi,
  type MigrationPlan,
  type MigrationResult,
  type MigrationTargetInput,
} from "@/lib/api/providerMigration";
import { TargetMigrationRow } from "./TargetMigrationRow";
import {
  createTargetDraft,
  MIGRATION_TARGET_IDS,
  type TargetDraft,
} from "./types";

interface ProviderMigrationDialogProps {
  open: boolean;
  sourceId: string;
  sourceName: string;
  sourceApiKey?: string;
  onOpenChange: (open: boolean) => void;
  onComplete?: (results: MigrationResult[]) => void;
}

export function ProviderMigrationDialog({
  open,
  sourceId,
  sourceName,
  sourceApiKey,
  onOpenChange,
  onComplete,
}: ProviderMigrationDialogProps) {
  const { t } = useTranslation();
  const [plans, setPlans] = useState<MigrationPlan[]>([]);
  const [drafts, setDrafts] = useState<Record<string, TargetDraft>>({});
  const [results, setResults] = useState<MigrationResult[]>([]);
  const [loading, setLoading] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [addToLive, setAddToLive] = useState(true);
  const [switchAfterAdd, setSwitchAfterAdd] = useState(false);

  const buildInput = useCallback(
    (app: AppId, draft?: TargetDraft): MigrationTargetInput => ({
      app,
      protocol: draft?.protocol,
      baseUrl: draft?.baseUrl || undefined,
      apiKey: draft?.apiKey || undefined,
      models: draft?.models,
      addToLive,
      switchAfterAdd: !appHas(app as AppId, "additive") && switchAfterAdd,
      acknowledgedWarnings: draft?.acknowledgedWarnings ?? [],
    }),
    [addToLive, switchAfterAdd],
  );

  const loadInitialPreview = useCallback(async () => {
    setLoading(true);
    setError(null);
    setResults([]);
    try {
      const preview = await providerMigrationApi.preview({
        sourceId,
        targets: MIGRATION_TARGET_IDS.map((app) => buildInput(app)),
      });
      setPlans(preview);
      setDrafts(
        Object.fromEntries(
          preview.map((plan) => [plan.app, createTargetDraft(plan)]),
        ),
      );
    } catch (previewError) {
      setError(
        previewError instanceof Error
          ? previewError.message
          : String(previewError),
      );
    } finally {
      setLoading(false);
    }
  }, [buildInput, sourceId]);

  useEffect(() => {
    if (open) {
      void loadInitialPreview();
    }
  }, [open, loadInitialPreview]);

  const patchDraft = (app: string, patch: Partial<TargetDraft>) => {
    setDrafts((current) => {
      const previous = current[app];
      if (!previous) return current;
      return { ...current, [app]: { ...previous, ...patch } };
    });
  };

  const mergePreview = (incoming: MigrationPlan[]) => {
    setPlans((current) => {
      const byApp = new Map(current.map((plan) => [plan.app, plan]));
      incoming.forEach((plan) => byApp.set(plan.app, plan));
      return MIGRATION_TARGET_IDS.flatMap((app) => {
        const plan = byApp.get(app);
        return plan ? [plan] : [];
      });
    });
    setDrafts((current) => {
      const next = { ...current };
      incoming.forEach((plan) => {
        if (!next[plan.app]) next[plan.app] = createTargetDraft(plan);
      });
      return next;
    });
  };

  const selectedApps = useMemo(
    () =>
      plans
        .filter(
          (plan) =>
            drafts[plan.app]?.selected &&
            plan.status !== "blocked" &&
            plan.status !== "unsupported",
        )
        .map((plan) => plan.app),
    [plans, drafts],
  );

  const hasSingleActiveSelection = selectedApps.some(
    (app) => !appHas(app, "additive"),
  );

  const handleMigrate = async () => {
    if (selectedApps.length === 0) return;
    setSubmitting(true);
    setError(null);
    setResults([]);
    try {
      const inputs = selectedApps.map((app) => buildInput(app, drafts[app]));
      const latest = (
        await providerMigrationApi.preview({
          sourceId,
          targets: inputs,
        })
      ).filter((plan) => selectedApps.includes(plan.app));
      mergePreview(latest);

      const hasBlockers = latest.some(
        (plan) => plan.status === "blocked" || plan.status === "unsupported",
      );
      const hasUnacknowledgedWarnings = latest.some((plan) =>
        plan.warnings.some(
          (code) => !drafts[plan.app]?.acknowledgedWarnings.includes(code),
        ),
      );
      if (hasBlockers || hasUnacknowledgedWarnings) {
        setError(t("providerMigration.reviewRequired"));
        return;
      }

      const committed = await providerMigrationApi.commit({
        sourceId,
        targets: latest.map((plan) => buildInput(plan.app, drafts[plan.app])),
      });
      setResults(committed);
      if (committed.some((result) => result.error)) {
        const anyCreated = committed.some((result) => result.created);
        toast.error(
          anyCreated
            ? t("providerMigration.partialSuccess")
            : t("providerMigration.allFailed"),
        );
      }
      onComplete?.(committed);
    } catch (migrationError) {
      setError(
        migrationError instanceof Error
          ? migrationError.message
          : String(migrationError),
      );
    } finally {
      setSubmitting(false);
    }
  };

  const createdCount = results.filter((result) => result.created).length;
  const failedCount = results.filter((result) => Boolean(result.error)).length;
  const summary =
    failedCount > 0 && createdCount > 0
      ? t("providerMigration.partialSuccess")
      : failedCount > 0
        ? t("providerMigration.allFailed")
        : createdCount > 0
          ? t("providerMigration.allCreated")
          : null;

  const formatResultError = (error: string) => {
    const separator = error.indexOf(":");
    const code = separator >= 0 ? error.slice(0, separator) : error;
    const detail = separator >= 0 ? error.slice(separator + 1).trim() : error;
    if (code === "warningsNotAcknowledged") {
      return t("providerMigration.reviewRequired");
    }
    return t(`providerMigration.issues.${code}`, {
      detail,
      defaultValue: t("providerMigration.issues.other", { detail: error }),
    });
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex max-h-[88vh] max-w-4xl flex-col overflow-hidden">
        <DialogHeader>
          <DialogTitle>{t("providerMigration.title")}</DialogTitle>
          <DialogDescription>
            {t("providerMigration.subtitle", { name: sourceName })}
          </DialogDescription>
        </DialogHeader>

        <div className="rounded-md bg-muted/40 px-3 py-2 text-xs text-fg-2">
          {t("providerMigration.sourceReadOnly")}
        </div>

        {error && <p className="text-sm text-danger">{error}</p>}
        {loading && (
          <p className="text-sm text-fg-2">{t("providerMigration.loading")}</p>
        )}

        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-1">
          {plans.map((plan) => {
            const draft = drafts[plan.app];
            if (!draft) return null;
            return (
              <TargetMigrationRow
                key={plan.app}
                plan={plan}
                draft={draft}
                sourceApiKey={sourceApiKey}
                onPatch={(patch) => patchDraft(plan.app, patch)}
              />
            );
          })}
        </div>

        {results.length > 0 && (
          <div className="max-h-44 space-y-2 overflow-y-auto rounded-md border p-3">
            {summary && <p className="text-sm font-medium">{summary}</p>}
            {results.map((result) => (
              <div key={result.app} className="text-xs">
                <span className="font-medium">
                  {APP_DISPLAY_NAME[result.app]}
                </span>
                <span className="ml-2 text-fg-2">
                  {result.created
                    ? t("providerMigration.created")
                    : t("providerMigration.notCreated")}
                  {result.switched
                    ? ` · ${t("providerMigration.switched")}`
                    : ""}
                </span>
                {result.warnings.map((code) => (
                  <p key={code} className="text-amber-600">
                    {t(`providerMigration.warnings.${code}`, {
                      defaultValue: t("providerMigration.warnings.other"),
                    })}
                  </p>
                ))}
                {result.error && (
                  <p className="text-danger">
                    {formatResultError(result.error)}
                  </p>
                )}
              </div>
            ))}
          </div>
        )}

        <DialogFooter className="flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex flex-col gap-2 text-xs sm:flex-row sm:items-center">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={addToLive}
                onChange={(event) => setAddToLive(event.target.checked)}
              />
              {t("providerMigration.addToLive")}
            </label>
            {hasSingleActiveSelection && (
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={switchAfterAdd}
                  onChange={(event) => setSwitchAfterAdd(event.target.checked)}
                />
                {t("providerMigration.switchAfterAdd")}
              </label>
            )}
          </div>
          <div className="flex gap-2">
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              {t("common.close")}
            </Button>
            <Button
              disabled={loading || submitting || selectedApps.length === 0}
              onClick={() => void handleMigrate()}
            >
              {submitting
                ? t("providerMigration.migrating")
                : t("providerMigration.migrate")}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
