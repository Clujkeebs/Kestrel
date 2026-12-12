/** Ready-made setups by Kestrel, installed like any .seed (previewed first; rules arrive as drafts). */
import resellerOs from "../starters/reseller-os.seed.json";
import studentOs from "../starters/student-os.seed.json";
import creatorOs from "../starters/creator-os.seed.json";
import freelancerOs from "../starters/freelancer-os.seed.json";

export interface Starter {
  seed: { name: string; description: string };
  who: string;
  what: string;
}

export const STARTERS: Starter[] = [
  {
    seed: resellerOs,
    who: "Card and collectibles resellers",
    what: "Card Inventory app with profit after fees · Lister, Pricer and Bookkeeper agents · ask-first rules for payments and messages",
  },
  {
    seed: studentOs,
    who: "Students",
    what: "Assignments app with due dates per class · Study Coach and Planner agents · ask-first rules for money and sign-ups",
  },
  {
    seed: creatorOs,
    who: "Content creators",
    what: "Content Board from idea to posted, per platform · Post Writer and Trend Scout agents · never posts as you without asking",
  },
  {
    seed: freelancerOs,
    who: "Freelancers and one-person businesses",
    what: "Clients app: quotes, invoices, who owes you · Proposal Writer and Bookkeeper agents · never sends or charges without asking",
  },
];
