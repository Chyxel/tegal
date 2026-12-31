# Getting Started with Tegal

**Status:** proposed user guide for the planned language. Examples may not compile until
the corresponding roadmap features are implemented.

## 1. Hello World

Create `src/main/tegal/com/example/Main.tgl`:

```java
package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
```

Build and run (planned commands):

```bash
gresik build
gresik run
```

## 2. Variables

```java
int age = 21;
var message = "Hello";
final int maximum = 100;
```

## 3. Functions

```java
public static int multiply(int a, int b) {
    return a * b;
}
```

## 4. Classes

```java
public class User {
    private String name;

    public User(String name) {
        this.name = name;
    }

    public String name() {
        return name;
    }
}
```

## 5. Interfaces and inheritance

```java
interface Printable {
    void print();
}

class Document implements Printable {
    public void print() {
        System.out.println("Document");
    }
}
```

## 6. Memory controls

```java
stack User local = new User("Local");
heap User dynamic = new User("Dynamic");
inline User embedded = new User("Embedded");
```

Use explicit ownership operations only when needed:

```java
borrow User view = local;
```

## 7. Important note

The snippets describe the intended design. Check the implementation status and supported
syntax in the release notes before using any feature in a real program.
