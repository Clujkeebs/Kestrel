import { useShallow } from "zustand/react/shallow";
import { useChat } from "../stores/chatStore";
import { useShell } from "../stores/shellStore";
import { ApprovalCard } from "./AiDrawer";

/**
 * Today's approval inbox: everything an agent is waiting on your OK for, answerable here
 * (one by one or all at once) without opening the chat. Hidden while the chat is open,
 * since the same cards are there.
 */
export function WaitingOnYou() {
  const approvals = useChat(useShallow((s) => s.approvals));
  const drawerOpen = useShell((s) => s.drawerOpen);
  const respond = useChat((s) => s.respond);
  if (approvals.length === 0 || drawerOpen) return null;
  return (
    <div className="mb-2 space-y-2 px-1" data-testid="waiting-on-you">
      <div className="flex items-center gap-2 px-2">
        <h3 className="flex-1 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">Waiting on your OK</h3>
        {approvals.length > 1 && (
          <>
            <button
              className="k-btn k-btn-accent !h-6 !text-[11.5px]"
              onClick={() => approvals.forEach((a) => respond(a.approvalId, true))}
            >
              Allow all {approvals.length}
            </button>
            <button className="k-btn !h-6 !text-[11.5px]" onClick={() => approvals.forEach((a) => respond(a.approvalId, false))}>
              Deny all
            </button>
          </>
        )}
      </div>
      {approvals.map((a) => (
        <ApprovalCard key={a.approvalId} a={a} />
      ))}
    </div>
  );
}
