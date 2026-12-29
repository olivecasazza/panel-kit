---- MODULE Gate ----
VARIABLES status, approval
Open == "o1"
Gated == "g1"
Init == status = "none" /\ approval = "none"
Create == /\ status = "none"
          /\ \E s \in {Open, Gated}: status' = s /\ approval' = IF s = Gated THEN "pending" ELSE "none"
Decide == approval = "pending" /\ approval' = "ok" /\ UNCHANGED status
Release == status = Gated /\ approval = "ok" /\ status' = Open /\ approval' = "none"
Close == status = Open /\ status' = "done" /\ UNCHANGED approval
Touch == status \in {Open, "done"} /\ UNCHANGED <<status, approval>>
Next == Create \/ Decide \/ Release \/ Close \/ Touch
Spec == Init /\ [][Next]_<<status, approval>>
====
