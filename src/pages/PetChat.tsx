import { useEffect, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

import type { ChatReplyView, ChatView, TurnView } from "../types/ai";

function errorText(error: unknown): string {
    return typeof error === "string" ? error : String(error);
}

// 펫 옆에 뜨는 반투명 대화창. 말을 보내면 답은 펫의 말풍선에 뜨고, 펼치면 지난 대화를 볼 수 있다.
// 요청은 Rust가 보낸다. 이 창은 키를 알지 못한다.
export default function PetChat() {
    const [params] = useSearchParams();
    const id = Number(params.get("id"));
    const [view, setView] = useState<ChatView | null>(null);
    const [turns, setTurns] = useState<TurnView[]>([]);
    const [text, setText] = useState("");
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [expanded, setExpanded] = useState(false);
    const inputRef = useRef<HTMLInputElement>(null);
    const historyRef = useRef<HTMLDivElement>(null);

    useEffect(() => {
        let active = true;
        invoke<ChatView>("get_chat", { id })
            .then((loaded) => {
                if (active) {
                    setView(loaded);
                    setTurns(loaded.turns);
                }
            })
            .catch((error) => {
                if (active) {
                    setError(errorText(error));
                }
            });
        return () => {
            active = false;
        };
    }, [id]);

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                getCurrentWindow().close().catch((error) => setError(errorText(error)));
            }
        };
        window.addEventListener("keydown", onKeyDown);
        return () => window.removeEventListener("keydown", onKeyDown);
    }, []);

    // 답을 받은 뒤 바로 이어서 적을 수 있게 입력란으로 돌아간다.
    useEffect(() => {
        if (!busy) {
            inputRef.current?.focus();
        }
    }, [busy, view]);

    // 지난 대화는 늘 가장 최근 말이 보이게 한다.
    useEffect(() => {
        const history = historyRef.current;
        if (history) {
            history.scrollTop = history.scrollHeight;
        }
    }, [turns, expanded]);

    const submit = async (event: React.FormEvent) => {
        event.preventDefault();
        const line = text.trim();
        if (!view || !view.ready || busy || !line) {
            return;
        }
        setBusy(true);
        setError(null);
        try {
            const reply = await invoke<ChatReplyView>("send_chat", { id, text: line });
            setTurns((previous) => [...previous, { speaker: "user", pet: view.pet, text: line }, { speaker: "pet", pet: reply.pet, text: reply.text }]);
            setText("");
        } catch (error) {
            // 답을 받지 못한 말은 입력란에 그대로 둔다. 다시 보낼 수 있다.
            setError(errorText(error));
        } finally {
            setBusy(false);
        }
    };

    const toggleHistory = async () => {
        const next = !expanded;
        try {
            await invoke("set_chat_expanded", { expanded: next });
            setExpanded(next);
        } catch (error) {
            setError(errorText(error));
        }
    };

    const close = () => getCurrentWindow().close().catch((error) => setError(errorText(error)));

    const unavailable = view !== null && !view.ready;
    const status = error ?? (unavailable ? "설정의 AI 탭에서 키와 모델을 정해야 말을 걸 수 있다." : busy ? "생각하는 중…" : "Enter로 보내기 · Esc로 닫기");

    return (
        <div className="chat-window">
            {expanded && (
                <div ref={historyRef} className="chat-panel chat-history">
                    {turns.length === 0 && <span className="chat-empty">아직 나눈 대화가 없다.</span>}
                    {turns.map((turn, index) => (
                        <div key={index} className={`chat-turn ${turn.speaker === "user" ? "is-user" : "is-pet"}`}>
                            <span className="chat-turn-pet">{turn.speaker === "user" ? `${turn.pet}에게` : turn.pet}</span>
                            {turn.text}
                        </div>
                    ))}
                </div>
            )}
            <form className="chat-panel chat-bar" onSubmit={submit} data-tauri-drag-region>
                <div className="chat-row" data-tauri-drag-region>
                    <input
                        ref={inputRef}
                        className="chat-input"
                        value={text}
                        onChange={(event) => setText(event.currentTarget.value)}
                        onKeyDown={(event) => {
                            // 한글 조합을 확정하는 Enter가 말을 보내지 않게 한다. WebKit의 조합 키 코드도 함께 본다.
                            if (event.key === "Enter" && (event.nativeEvent.isComposing || event.keyCode === 229)) {
                                event.preventDefault();
                            }
                        }}
                        placeholder={view ? `${view.pet}에게 말 걸기` : ""}
                        maxLength={view?.maxInputChars}
                        disabled={view === null || unavailable || busy}
                        aria-label="펫에게 할 말"
                        autoFocus
                    />
                    <button type="submit" className="chat-button" disabled={view === null || unavailable || busy || !text.trim()} aria-label="보내기" title="보내기">
                        ➤
                    </button>
                    <button type="button" className="chat-button" onClick={toggleHistory} aria-label={expanded ? "지난 대화 접기" : "지난 대화 보기"} title={expanded ? "지난 대화 접기" : "지난 대화 보기"}>
                        {expanded ? "▾" : "▴"}
                    </button>
                    <button type="button" className="chat-button" onClick={close} aria-label="닫기" title="닫기">
                        ✕
                    </button>
                </div>
                <div className={`chat-status${error ? " is-error" : ""}`} title={error ?? undefined} data-tauri-drag-region>
                    {status}
                </div>
            </form>
        </div>
    );
}
