// Commit decompiler-derived params of callees, then decompile given functions.
// Usage: -postScript Fix.java <outfile> <addr1> <addr2> ...
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.pcode.*;
import ghidra.program.model.symbol.*;
import java.io.*;
import java.util.*;

public class Fix extends GhidraScript {
    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        String out = args[0];
        DecompInterface di = new DecompInterface();
        di.openProgram(currentProgram);
        FunctionManager fm = currentProgram.getFunctionManager();
        List<Function> targets = new ArrayList<>();
        for (int i = 1; i < args.length; i++) targets.add(fm.getFunctionAt(toAddr(args[i])));
        Set<Function> callees = new LinkedHashSet<>();
        for (Function t : targets) callees.addAll(t.getCalledFunctions(monitor));
        int n = 0;
        for (Function c : callees) {
            if (c.isThunk() || c.isExternal()) continue;
            if (c.getSignatureSource() == SourceType.USER_DEFINED || c.getSignatureSource() == SourceType.IMPORTED) continue;
            if (c.getBody().getNumAddresses() > 4000) continue;
            DecompileResults r = di.decompileFunction(c, 60, monitor);
            if (r == null || !r.decompileCompleted()) continue;
            HighFunction hf = r.getHighFunction();
            try {
                HighFunctionDBUtil.commitParamsToDatabase(hf, true, HighFunctionDBUtil.ReturnCommitOption.COMMIT, SourceType.ANALYSIS);
                n++;
            } catch (Exception e) { }
        }
        println("committed " + n);
        di.flushCache();
        try (PrintWriter pw = new PrintWriter(new FileWriter(out))) {
            for (Function f : targets) {
                DecompileResults r = di.decompileFunction(f, 300, monitor);
                pw.println("\n// ===== " + f.getName() + " @" + f.getEntryPoint());
                if (r != null && r.decompileCompleted()) pw.println(r.getDecompiledFunction().getC());
                else pw.println("// failed " + (r == null ? "" : r.getErrorMessage()));
            }
        }
    }
}
