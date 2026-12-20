// Decompile functions referencing any defined string containing one of the given needles.
// Usage: -postScript StrRefs.java <outfile> <needle1> <needle2> ...
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.data.*;
import java.io.*;
import java.util.*;

public class AddrRefs extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String out = args[0];
        List<String> needles = new ArrayList<>(Arrays.asList(args).subList(1, args.length));
        ReferenceManager rm = currentProgram.getReferenceManager();
        FunctionManager fm = currentProgram.getFunctionManager();
        Map<Function, Set<String>> hits = new LinkedHashMap<>();
        for (String n : needles) {
            ghidra.program.model.address.Address a = toAddr(n);
            for (int off = 0; off < 4; off++) {
                for (Reference r : rm.getReferencesTo(a.add(off))) {
                    Function f = fm.getFunctionContaining(r.getFromAddress());
                    if (f != null) hits.computeIfAbsent(f, k -> new TreeSet<>()).add(n);
                }
            }
        }
        DecompInterface di = new DecompInterface();
        di.openProgram(currentProgram);
        try (PrintWriter pw = new PrintWriter(new FileWriter(out))) {
            for (Map.Entry<Function, Set<String>> e : hits.entrySet()) {
                Function f = e.getKey();
                pw.println("\n// ===== " + f.getName() + " @" + f.getEntryPoint() + " strings=" + e.getValue());
                DecompileResults r = di.decompileFunction(f, 300, monitor);
                if (r != null && r.decompileCompleted()) pw.println(r.getDecompiledFunction().getC());
                else pw.println("// failed");
            }
        }
        println("functions: " + hits.size());
    }
}
