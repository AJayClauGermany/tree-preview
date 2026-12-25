package com.example;

import java.util.List;

public class Sample<T> extends Base implements Runnable {
    private static final int MAX = 10;
    private int a, b;

    public Sample(int a) {
        this.a = a;
    }

    @Override
    public void run() {
        System.out.println(a);
    }

    static <R> List<R> map(List<R> in) throws Exception {
        return in;
    }

    enum Level {
        LOW, HIGH(2);

        int weight() {
            return 1;
        }
    }

    interface Callback {
        void done(String result);
    }

    record Point(int x, int y) {}
}

@interface Marker {
    String value() default "";
}
