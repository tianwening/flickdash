import { useState } from "react";
import { Action, ActionPanel, List, Network, showToast } from "@flickdash/api";
import { apiHeaders } from "../lib/github";
import { t, type MessageKey } from "../lib/i18n";

export interface GitHubListItem {
  id: string;
  title: string;
  subtitle: string;
  url: string;
}

export type PageParseResult =
  | { ok: true; items: GitHubListItem[]; hasNext: boolean }
  | { ok: false; code: string };

export interface GitHubListProps {
  title: string;
  token: string;
  urlForPage: (page: number) => string;
  initialItems: GitHubListItem[];
  initialHasNext: boolean;
  parsePage: (
    status: number,
    body: string,
    headers: Record<string, string>,
    page: number,
  ) => PageParseResult;
}

export function GitHubList({
  title,
  token,
  urlForPage,
  initialItems,
  initialHasNext,
  parsePage,
}: GitHubListProps) {
  const [page, setPage] = useState(1);
  const [items, setItems] = useState(initialItems);
  const [hasNext, setHasNext] = useState(initialHasNext);
  const [busy, setBusy] = useState(false);

  const loadPage = async (target: number) => {
    if (busy || target < 1) return;
    setBusy(true);
    try {
      const response = await Network.fetch({
        url: urlForPage(target),
        headers: apiHeaders(token),
      });
      const parsed = parsePage(response.status, response.body, response.headers, target);
      if (!parsed.ok) {
        void showToast({ style: "error", title: t(parsed.code as MessageKey) });
        return;
      }
      setItems(parsed.items);
      setHasNext(parsed.hasNext);
      setPage(target);
    } catch {
      void showToast({ style: "error", title: t("error.github.network") });
    } finally {
      setBusy(false);
    }
  };

  const paginationActions = (
    <>
      <Action
        title={t("action.nextPage")}
        onAction={() => void loadPage(page + 1)}
        disabled={busy || !hasNext}
      />
      <Action
        title={t("action.previousPage")}
        onAction={() => void loadPage(page - 1)}
        disabled={busy || page <= 1}
      />
    </>
  );

  return (
    <List
      isLoading={busy}
      navigationTitle={`${title} · ${t("results.page", { page })}`}
      actions={<ActionPanel>{paginationActions}</ActionPanel>}
    >
      {items.map((item) => (
        <List.Item
          key={item.id}
          id={item.id}
          title={item.title}
          subtitle={item.subtitle}
          actions={
            <ActionPanel>
              <Action.OpenInBrowser
                title={t("action.openInBrowser")}
                url={item.url}
                autoFocus
              />
              <Action.CopyToClipboard title={t("action.copyUrl")} content={item.url} />
              <ActionPanel.Section title={t("results.page", { page })}>
                {paginationActions}
              </ActionPanel.Section>
            </ActionPanel>
          }
        />
      ))}
      {items.length === 0 ? (
        <List.EmptyView
          title={t("results.empty")}
          actions={<ActionPanel>{paginationActions}</ActionPanel>}
        />
      ) : null}
    </List>
  );
}
