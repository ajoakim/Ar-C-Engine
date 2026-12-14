# 76-01 summary

Done as planned. Findings: the gate's script files shared one temp path between parallel test threads, so a golden once depended on which control ran at the same moment; each call now has its own directory. All 21 controls were rejected on the first run, which was checked by looking at the contact sheet and by the test, not assumed. The first window test run used all the memory of the machine: the offscreen software adapter has no present to wait on, so the test reads the frame back every eighth frame.
