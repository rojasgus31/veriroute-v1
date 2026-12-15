"use client";

import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { ArrowUpIcon, BotIcon, MessageSquareIcon, NetworkIcon, TriangleAlertIcon } from "lucide-react";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { TooltipProvider } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { EmptyState, PageHeader, Spinner, TAP } from "../parts";
import type { ReactNode } from "react";
import type { ChatItem, Studio } from "../useStudio";
import { LinkCards, extractLinks } from "./LinkCards";
import { MessageMarkdown } from "./Markdown";
import { ReceiptCard } from "./ReceiptCard";
import { ReceiptPanel, ReceiptWalletContext } from "./ReceiptPanel";
import { WalletActionCard } from "./WalletActionCard";
import { setActionSignature } from "../receiptStore";
import { ThinkingIndicator } from "./ThinkingIndicator";

function UserMessage({ item }: { item: ChatItem }) {
  return (
    <div className="flex justify-end duration-200 animate-in fade-in-0 slide-in-from-bottom-1">
      <div className="max-w-[85%] rounded-2xl rounded-br-md border border-border bg-secondary px-4 py-3 text-[15px] leading-7 whitespace-pre-wrap break-words text-secondary-foreground">
        {item.text}
      </div>
    </div>
  );
}

function AssistantMessage({ item }: { item: ChatItem }) {
  const wallet = useContext(ReceiptWalletContext);
  const [actionSigned, setActionSigned] = useState(false);
  const links = useMemo(() => (item.error ? [] : extractLinks(item.text)), [item.text, item.error]);
  return (
    <div className="flex gap-3 duration-300 animate-in fade-in-0 slide-in-from-bottom-1">
      <Avatar className="mt-0.5 size-8 bg-muted">
        <AvatarFallback className="bg-transparent text-primary">
          <BotIcon className="size-4" />
        </AvatarFallback>
      </Avatar>
      <div className="min-w-0 flex-1">
        {item.error ? (
          <Alert variant="destructive">
            <TriangleAlertIcon />
            <AlertTitle>Request failed</AlertTitle>
            <AlertDescription>{item.text}</AlertDescription>
          </Alert>
        ) : (
          <MessageMarkdown>{item.text}</MessageMarkdown>
        )}
        {!item.error && <LinkCards links={links} />}
        {item.receipt && <ReceiptCard receipt={item.receipt} />}
        {item.walletAction && (
          <WalletActionCard
            action={item.walletAction}
            wallet={wallet}
            onResult={(signature) => {
              if (item.issued) setActionSignature(item.issued.receipt, signature);
              setActionSigned(true);
            }}
          />
        )}
        {item.issued && item.details && (
          <ReceiptPanel
            key={actionSigned ? "signed" : "pending"}
            issued={item.issued}
            details={item.details}
          />
        )}
      </div>
    </div>
  );
}

function Message({ item }: { item: ChatItem }) {
  return item.role === "user" ? <UserMessage item={item} /> : <AssistantMessage item={item} />;
}

/**
 * The conversation layout: header, a toolbar slot for the model and privacy controls, the message
 * log, the thinking indicator and the composer. Gateway chat and personal OpenRouter chat both use it.
 */
export function ChatSurface({
  title, description, toolbar, items, sending, thinkingModel, canSend, onSend, empty, booting = false,
  placeholder = "Message the model", maxBytes, notice,
}: {
  title: string;
  description: string;
  toolbar: ReactNode;
  items: ChatItem[];
  sending: boolean;
  thinkingModel: string;
  /** Everything except having text to send. */
  canSend: boolean;
  onSend: (text: string) => void;
  empty: ReactNode;
  booting?: boolean;
  placeholder?: string;
  maxBytes?: number;
  notice?: ReactNode;
}) {
  const [prompt, setPrompt] = useState("");
  const endRef = useRef<HTMLDivElement>(null);
  const dockRef = useRef<HTMLDivElement>(null);
  /** The composer is sticky, so the newest message must scroll clear of it. */
  const [dockHeight, setDockHeight] = useState(160);
  const tooLong = maxBytes !== undefined && new TextEncoder().encode(prompt).length > maxBytes;
  const ready = canSend && !sending && !!prompt.trim() && !tooLong;

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "end" });
  }, [items.length, sending, dockHeight]);

  useEffect(() => {
    const el = dockRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setDockHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  function submit() {
    if (!ready) return;
    const text = prompt;
    setPrompt("");
    onSend(text);
  }

  return (
    <TooltipProvider>
      <div className="flex min-h-0 flex-1 flex-col">
        <PageHeader title={title} description={description} />
        {toolbar}

        <div role="log" aria-live="polite" aria-relevant="additions" className="flex flex-1 flex-col gap-6 pb-6">
          {items.length === 0 && !sending && (
            booting ? (
              <div className="grid gap-3">
                <Skeleton className="h-4 w-2/3" />
                <Skeleton className="h-4 w-1/2" />
              </div>
            ) : empty
          )}

          {items.map((m) => (
            <Message key={m.id} item={m} />
          ))}

          {sending && <ThinkingIndicator model={thinkingModel} />}
          <div ref={endRef} style={{ scrollMarginBottom: dockHeight + 16 }} />
        </div>

        <div ref={dockRef} className="sticky bottom-0 -mx-4 border-t bg-background px-4 pt-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] sm:-mx-6 sm:px-6 lg:mx-0 lg:px-0">
          {notice}
          <div
            className={cn(
              "flex items-end gap-2 rounded-xl border border-border bg-card p-1.5 pl-4 transition-[border-color,box-shadow] duration-200",
              "focus-within:border-primary/60 focus-within:ring-3 focus-within:ring-primary/15"
            )}
          >
            <Textarea
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  submit();
                }
              }}
              placeholder={placeholder}
              aria-label="Message"
              rows={1}
              className="max-h-40 min-h-10 flex-1 resize-none border-0 bg-transparent px-0 py-2 shadow-none outline-none focus-visible:border-0 focus-visible:ring-0 focus-visible:outline-none chat-input"
            />
            <Button
              onClick={submit}
              disabled={!ready}
              aria-label="Send message"
              size="icon-lg"
              className="shrink-0 rounded-xl"
            >
              {sending ? <Spinner /> : <ArrowUpIcon />}
            </Button>
          </div>
          {tooLong && <p role="status" className="m-0 mt-1.5 text-xs text-destructive">Prompts can be up to {maxBytes?.toLocaleString()} bytes.</p>}
          <p className="m-0 mt-1.5 hidden text-xs text-muted-foreground sm:block">
            <kbd className="font-sans">Enter</kbd> to send, <kbd className="font-sans">Shift</kbd>+<kbd className="font-sans">Enter</kbd> for a new line.
          </p>
        </div>
      </div>
    </TooltipProvider>
  );
}

export function ChatView({ s, onNeedKey, goto, source }: { s: Studio; onNeedKey: () => void; goto: (v: "providers" | "account") => void; source?: ReactNode }) {
  const items = s.models.map((m) => ({
    value: m.id,
    label: `${m.id}${m.ready === false ? " (key needed)" : ""}`,
  }));
  const noSession = !s.apiKey;

  const toolbar = (
    <div className="mb-5 flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
      {source}
      <span id="model-label" className="shrink-0 text-sm text-muted-foreground">Model</span>
      {s.booting ? (
        <Skeleton className="h-11 w-full rounded-lg sm:h-9 sm:w-80" />
      ) : s.models.length === 0 ? (
        <span className="text-sm text-muted-foreground">No models registered</span>
      ) : (
        <Select
          items={items}
          value={s.selectedModel}
          onValueChange={(v) => {
            if (!v) return;
            s.setSelectedModel(v);
            if (s.models.find((m) => m.id === v)?.ready === false) onNeedKey();
          }}
        >
          <SelectTrigger aria-labelledby="model-label" className="h-11 w-full sm:h-9 sm:w-80">
            <SelectValue placeholder="Choose a model" />
          </SelectTrigger>
          <SelectContent>
            {items.map((i) => (
              <SelectItem key={i.value} value={i.value}>{i.label}</SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
    </div>
  );

  const empty = s.models.length === 0 ? (
    <EmptyState
      icon={NetworkIcon}
      title="No models yet"
      action={<Button className={TAP} onClick={() => goto("providers")}>Add a provider</Button>}
    >
      Register a provider, then add its API key. Its models show up here.
    </EmptyState>
  ) : noSession ? (
    <EmptyState
      icon={MessageSquareIcon}
      title="Start a session to chat"
      action={<Button className={TAP} onClick={() => goto("account")}>Open account</Button>}
    >
      A session gives you an API key and a credit balance.
    </EmptyState>
  ) : (
    <EmptyState icon={MessageSquareIcon} title="Ask anything">
      Each reply comes with a receipt showing the provider, its trust score and what it cost.
    </EmptyState>
  );

  return (
    <ChatSurface
      title="Chat"
      description="Requests go to the highest-trust provider that is ready."
      toolbar={toolbar}
      items={s.messages}
      sending={s.sending}
      thinkingModel={s.selectedModel}
      canSend={!noSession && !!s.selectedModel}
      onSend={(text) => void s.send(text)}
      empty={empty}
      booting={s.booting}
      notice={noSession && !s.booting && s.messages.length > 0 ? (
        <p className="m-0 mb-2 text-sm text-muted-foreground">Start a session in Account to send messages.</p>
      ) : null}
    />
  );
}
