import { x } from "./x";
export * from "./y";

export interface User {
  id: number;
  greet(name: string): void;
}

export type Id = string | number;
export type Shape = {
  kind: string;
};

export enum Color {
  Red,
  Blue = "blue",
}

@Component({ selector: "app" })
export class Service<T> extends Base implements IService {
  private cache: Map<string, T> = new Map();

  constructor(private readonly http: Http) {
    super();
  }

  @Input()
  async load(id: string): Promise<T> {
    return this.http.get(id);
  }

  handler = (e: Event): void => {
    console.log(e);
  };
}

export abstract class Shape2 {
  abstract area(): number;
}

export const LIMIT: number = 5;
export const add = (a: number, b: number): number => a + b;
const a = 1, b = function (q: string) { return q; };

export default function main(argv: string[]): void {
  console.log(argv);
}

declare module "foo" {
  export function bar(): void;
}

namespace Utils {
  export function pad(s: string): string { return s; }
}

function over(a: string): void;
function over(a: any) {}
